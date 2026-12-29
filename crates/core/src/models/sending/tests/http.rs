//! Against a small server on this computer.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
    time::Duration,
};

use serde_json::json;

use crate::{
    models::{AuthHeaders, Http, Transport, WireFailure, WireRequest},
    protocol::Secret,
    test_support::run_scope,
};

/// Answers one request with this text, and returns what was asked.
fn server(answer: &'static str) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}/ask", listener.local_addr().expect("an address"));
    let asked = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("someone asks");
        let mut reader = BufReader::new(stream.try_clone().expect("the same connection"));
        let (mut head, mut length) = (String::new(), 0);
        while !head.ends_with("\r\n\r\n") {
            let before = head.len();
            reader.read_line(&mut head).expect("a line");
            let line = head[before..].to_lowercase();
            if let Some(size) = line.strip_prefix("content-length:") {
                length = size.trim().parse().expect("a number");
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).expect("the body");
        stream.write_all(answer.as_bytes()).expect("still open");
        head + &String::from_utf8(body).expect("text")
    });
    (address, asked)
}

fn request(url: String, body: Option<serde_json::Value>) -> WireRequest {
    WireRequest {
        url,
        headers: vec![("x-program".into(), "rusty".into())],
        body,
        starts_slowly: false,
    }
}

fn auth() -> AuthHeaders {
    AuthHeaders {
        headers: vec![("authorization".into(), Secret::new("Bearer me".into()))],
    }
}

#[tokio::test]
async fn an_answer_arrives_in_frames() {
    let (url, asked) =
        server("HTTP/1.1 200 OK\r\nconnection: close\r\n\r\ndata: one\n\ndata: two\n");
    let http = Http::new().expect("encryption works");
    let request = request(url, Some(json!({ "a": 1 })));
    let mut frames = http
        .send(request, &auth(), &run_scope())
        .await
        .expect("it answers");
    let mut data = Vec::new();
    while let Some(frame) = frames.next().await {
        data.push(frame.expect("no failure").data);
    }
    assert_eq!(data, ["one", "two"]);
    let asked = asked.join().expect("the server ends");
    assert!(asked.starts_with("POST /ask"), "{asked}");
    assert!(asked.contains("x-program: rusty") && asked.contains("authorization: Bearer me"));
    assert!(asked.ends_with(r#"{"a":1}"#), "{asked}");
}

#[tokio::test]
async fn a_refusal_keeps_what_the_provider_said() {
    for (header, wait) in [
        ("retry-after: 7", 7_000),
        ("retry-after-ms: 90\r\nretry-after: 7", 90),
    ] {
        let answer = format!("HTTP/1.1 429 No\r\n{header}\r\nconnection: close\r\n\r\ntoo much");
        let (url, _) = server(answer.leak());
        let http = Http::new().expect("encryption works");
        let failure = http.fetch(request(url, None), &auth()).await;
        let expected = WireFailure::Status {
            status: 429,
            retry_after: Some(Duration::from_millis(wait)),
            body: "too much".into(),
        };
        assert_eq!(failure, Err(expected));
    }
}

#[tokio::test]
async fn a_redirect_is_refused() {
    let (url, _) =
        server("HTTP/1.1 302 Go\r\nlocation: http://127.0.0.1:1/\r\ncontent-length: 0\r\n\r\n");
    let http = Http::new().expect("encryption works");
    let failure = http.fetch(request(url, None), &auth()).await;
    assert!(
        matches!(failure, Err(WireFailure::Status { status: 302, .. })),
        "{failure:?}"
    );
}

#[tokio::test]
async fn a_token_exchange_never_repeats_what_was_said() {
    let http = Http::new().expect("encryption works");
    let form = || vec![("token".to_owned(), Secret::new("a b".into()))];
    let (url, asked) = server("HTTP/1.1 200 OK\r\nconnection: close\r\n\r\nnew");
    let new = http.exchange(&url, form()).await.expect("it answers");
    assert_eq!(new.reveal(), "new");
    assert!(asked.join().expect("it ends").ends_with("token=a+b"));
    let (url, _) = server("HTTP/1.1 400 No\r\nconnection: close\r\n\r\nbad token a b");
    let failure = http.exchange(&url, form()).await.err();
    assert!(matches!(failure, Some(WireFailure::Status { body, .. }) if body.is_empty()));
}

#[tokio::test]
async fn a_missing_provider_and_a_cancelled_run_are_told_apart() {
    let http = Http::new().expect("encryption works");
    let nobody = || request("http://127.0.0.1:1/?key=mine".into(), None);
    let failure = http.fetch(nobody(), &auth()).await;
    let Err(WireFailure::Connection(why)) = failure else {
        panic!("a connection failure was expected: {failure:?}");
    };
    assert!(why.contains("refused") && !why.contains("mine"), "{why}");
    let scope = run_scope();
    scope.cancel.cancel();
    let (url, _) = quiet_server();
    let failure = http.send(request(url, None), &auth(), &scope).await.err();
    assert_eq!(failure, Some(WireFailure::Cancelled));
}

/// Accepts the connection and says nothing.
fn quiet_server() -> (String, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("an address");
    (format!("http://{address}/"), listener)
}

/// Waiting would take minutes, so the clock is moved when the server has the request.
#[tokio::test]
async fn a_server_that_loads_its_model_gets_more_time() {
    for (starts_slowly, minutes) in [(false, 3), (true, 10)] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
        let listener = listener.expect("a free port");
        let address = listener.local_addr().expect("an address");
        let http = Http::new().expect("encryption works");
        let request = WireRequest {
            starts_slowly,
            ..request(format!("http://{address}/"), Some(json!({})))
        };
        let (auth, scope) = (auth(), run_scope());
        let sent = http.send(request, &auth, &scope);
        let silent = async {
            let connection = listener.accept().await.expect("someone asks");
            tokio::time::pause();
            let start = tokio::time::Instant::now();
            // Longer than any limit.
            tokio::time::sleep(Duration::from_secs(3_600)).await;
            (connection, start)
        };
        let start = tokio::time::Instant::now();
        tokio::select! {
            answer = sent => assert_eq!(answer.err(), Some(WireFailure::TimedOut)),
            _ = silent => panic!("it waits too long"),
        }
        assert_eq!(start.elapsed().as_secs() / 60, minutes);
        tokio::time::resume();
    }
}
