//! `web_fetch`.

use std::{
    io::{BufRead, BufReader, Write},
    net::{IpAddr, TcpListener},
    sync::Arc,
    thread,
};

use serde_json::json;

use super::support::{call, done, failed};
use crate::{
    protocol::{Model, ToolOutcome, ToolProblem},
    test_support::{fake_model::says, run_scope},
    tools::KeptOutputs,
    web::pages::{is_public, PageReader, WebFetch},
};

/// A site that gives one of these answers to each visitor, in order.
fn site(answers: Vec<String>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("an address");
    thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().expect("someone asks");
            let reader = BufReader::new(stream.try_clone().expect("the same connection"));
            for line in reader.lines() {
                if line.expect("a line").is_empty() {
                    break;
                }
            }
            // The reader may hang up before the end of a page that is too long.
            drop(stream.write_all(answer.as_bytes()));
        }
    });
    format!("http://localhost:{}/page", address.port())
}

fn page(kind: &str, body: &str) -> String {
    format!("HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-type: {kind}\r\n\r\n{body}")
}

fn redirect(to: &str) -> String {
    format!(
        "HTTP/1.1 302 Found\r\nconnection: close\r\nlocation: {to}\r\ncontent-length: 0\r\n\r\n"
    )
}

/// Everything but the address of the computers in a cloud, so that a test can have a site of its own.
fn almost_all(address: IpAddr) -> bool {
    address != IpAddr::from([169, 254, 169, 254])
}

async fn fetch_with(rule: fn(IpAddr) -> bool, url: &str) -> (ToolOutcome, Arc<KeptOutputs>) {
    let outputs = Arc::<KeptOutputs>::default();
    let tool = WebFetch::new(
        PageReader::new(rule).expect("encryption works"),
        outputs.clone(),
        None,
    );
    (
        call(tool, json!({ "url": url }), &run_scope()).await,
        outputs,
    )
}

async fn fetch(url: &str) -> ToolOutcome {
    fetch_with(almost_all, url).await.0
}

#[tokio::test]
async fn a_page_is_read_as_text() {
    let html =
        "<html><script>no()</script><h1>Title</h1><p>Hello <a href=\"/x\">you</a></p></html>";
    let url = site(vec![page("text/html; charset=utf-8", html)]);
    let text = done(fetch(&url).await);
    assert!(
        text.starts_with(&format!("The page {url} says:\n")),
        "{text}"
    );
    assert!(
        text.contains("Title") && text.contains("Hello") && text.contains("/x"),
        "{text}"
    );
    assert!(!text.contains("no()") && !text.contains("<p>"), "{text}");
    let url = site(vec![page("application/json", "{\"a\": 1}")]);
    assert!(done(fetch(&url).await).ends_with("{\"a\": 1}"));
}

#[tokio::test]
async fn the_rest_of_a_long_page_is_kept() {
    let body: String = (1..=5_000).map(|line| format!("line {line}\n")).collect();
    let url = site(vec![page("text/plain", &body)]);
    let (outcome, outputs) = fetch_with(almost_all, &url).await;
    let text = done(outcome);
    assert!(text.len() < 17_000, "{}", text.len());
    assert!(
        text.contains("of 5000 lines. read_output 1 has all of it"),
        "{text}"
    );
    let next = outputs.keep(run_scope().conversation, "x".into(), "y");
    assert_eq!(next, 2, "one text was kept");
    let one_line = site(vec![page(
        "text/plain",
        &format!("a\n{}", "é".repeat(20_000)),
    )]);
    assert!(done(fetch(&one_line).await).len() > 15_000);
}

#[tokio::test]
async fn a_long_page_gives_what_it_says_about_the_request() {
    let body: String = (1..=500).map(|line| format!("line {line}\n")).collect();
    let body = body.replace("line 250\n", "The limit is 7.\n");
    let models = [None, Some(says(r#"{"ranges":[{"from":250,"to":250}]}"#))];
    for (model, expected) in models
        .into_iter()
        .zip(["[lines 242-258]", "[lines 250-250]"])
    {
        let url = site(vec![page("text/plain", &body)]);
        let small_model = model.map(|model| -> Arc<dyn Model> { model });
        let pages = PageReader::new(almost_all).expect("encryption works");
        let tool = WebFetch::new(pages, Arc::default(), small_model);
        let arguments = json!({ "url": url, "request": "What is the limit?" });
        let text = done(call(tool, arguments, &run_scope()).await);
        assert!(
            text.contains(expected) && text.contains("The limit is 7."),
            "{text}"
        );
        assert!(!text.contains("line 1\n"), "{text}");
        assert!(text.contains("of 500 lines. read_output 1"), "{text}");
    }
}

#[tokio::test]
async fn an_endless_page_is_cut() {
    let url = site(vec![page("text/plain", &"x".repeat(3 * 1024 * 1024))]);
    let text = done(fetch(&url).await);
    assert!(
        text.ends_with("[The page is very long, and its end was not read.]"),
        "{}",
        text.len()
    );
}

#[tokio::test]
async fn a_page_can_send_us_on_but_not_to_a_local_address_or_forever() {
    let end = site(vec![page("text/plain", "arrived")]);
    let text = done(fetch(&site(vec![redirect(&end)])).await);
    assert_eq!(text, format!("The page {end} says:\narrived"));
    let table = [
        ("http://169.254.169.254/latest", 1, "local network"),
        ("file:///etc/passwd", 1, "302 Found"),
        ("/page", 7, "without end"),
    ];
    for (to, times, expected) in table {
        let (_, text) = failed(fetch(&site(vec![redirect(to); times])).await);
        assert!(text.contains(expected), "{to}: {text}");
    }
}

#[tokio::test]
async fn nothing_local_can_be_read() {
    let url = site(vec![page("text/plain", "private")]);
    let addresses = [
        url.as_str(),
        "http://127.0.0.1:9/",
        "http://2130706433/",
        "http://[::1]/",
        "http://192.168.1.1/",
    ];
    for address in addresses {
        let (problem, text) = failed(fetch_with(is_public, address).await.0);
        assert_eq!(problem, ToolProblem::WorkFailed);
        assert!(text.contains("local network"), "{address}: {text}");
    }
}

#[test]
fn only_public_addresses_are_public() {
    let public = [
        "8.8.8.8",
        "100.63.0.1",
        "172.32.0.1",
        "2606:4700::1111",
        "::ffff:8.8.8.8",
    ];
    let local = [
        "0.0.0.0",
        "10.1.1.1",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.169.254",
        "172.16.0.1",
        "192.0.0.1",
        "192.168.0.1",
        "198.18.0.1",
        "203.0.113.1",
        "224.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "fc00::1",
        "fe80::1",
        "ff02::1",
        "64:ff9b::a00:1",
        "2001:db8::1",
        "2001:0:1::1",
        "2002:a00:1::1",
        "::ffff:192.168.0.1",
    ];
    let check = |address: &str| is_public(address.parse().expect("an address"));
    for address in public {
        assert!(check(address), "{address}");
    }
    for address in local {
        assert!(!check(address), "{address}");
    }
}

#[tokio::test]
async fn a_page_without_text_says_why() {
    let missing = "HTTP/1.1 404 Not Found\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";
    let table = [
        (missing.to_owned(), "404 Not Found"),
        (
            page("application/pdf", "%PDF"),
            "no text but application/pdf",
        ),
        (page("text/html", "<script>run()</script>"), "JavaScript"),
    ];
    for (answer, expected) in table {
        let (_, text) = failed(fetch(&site(vec![answer])).await);
        assert!(text.contains(expected), "{text}");
        assert!(text.ends_with("Use another page."), "{text}");
    }
    for (address, expected) in [("docs.rs", "no address"), ("ftp://a.com", "http or https")] {
        let (_, text) = failed(fetch(address).await);
        assert!(text.contains(expected), "{text}");
    }
}

#[tokio::test]
async fn a_secret_is_not_put_into_an_address() {
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123";
    let url = format!("{}?q={secret}", site(vec![page("text/plain", "got it")]));
    let (problem, text) = failed(fetch(&url).await);
    assert_eq!(problem, ToolProblem::Refused);
    assert!(!text.contains(secret), "{text}");
}

#[tokio::test]
async fn stopping_the_run_stops_reading() {
    let scope = run_scope();
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let silent = format!("http://{}/", listener.local_addr().expect("an address"));
    let tool = WebFetch::new(
        PageReader::new(almost_all).expect("encryption works"),
        Arc::default(),
        None,
    );
    let cancel = scope.cancel.clone();
    let reading = call(tool, json!({ "url": silent }), &scope);
    let stop = async {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        cancel.cancel();
    };
    let (outcome, ()) = tokio::join!(reading, stop);
    assert_eq!(outcome, ToolOutcome::Stopped { facts: Vec::new() });
}
