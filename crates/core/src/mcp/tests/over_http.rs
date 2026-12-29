//! Servers at an address, which know the newest protocol.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use super::support::{bench, call, names, text};
use crate::protocol::{CredentialName, McpConnection, McpServer, McpTools};

/// What the server got: the head of each request, and its method.
type Seen = Arc<Mutex<Vec<(String, String)>>>;

async fn server(header: &str) -> (McpServer, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let address = listener.local_addr().expect("it listens");
    let seen = Seen::default();
    let told = seen.clone();
    tokio::spawn(async move {
        while let Ok((visitor, _)) = listener.accept().await {
            tokio::spawn(serve(visitor, told.clone()));
        }
    });
    let server = McpServer {
        name: "web".into(),
        connection: McpConnection::Address {
            url: format!("http://{address}/mcp"),
        },
        credentials: vec![(header.into(), CredentialName("key of web".into()))],
        answers_within: Duration::from_secs(5),
    };
    (server, seen)
}

/// Answers one request.
async fn serve(mut visitor: TcpStream, seen: Seen) {
    let mut request = String::new();
    let (head, body) = loop {
        let mut part = [0; 4096];
        let read = visitor.read(&mut part).await.expect("the test runs");
        request += &String::from_utf8_lossy(&part[..read]);
        if let Some((head, body)) = request.split_once("\r\n\r\n") {
            if let Ok(body) = serde_json::from_str::<Value>(body) {
                break (head.to_lowercase(), body);
            }
        }
        assert!(read > 0, "it broke off: {request}");
    };
    let method = body["method"].as_str().unwrap_or_default().to_owned();
    let result = match method.as_str() {
        "server/discover" => json!({
            "resultType": "complete", "supportedVersions": ["2026-07-28"], "capabilities": { "tools": {} },
            "ttlMs": 0, "cacheScope": "private"
        }),
        "tools/list" => json!({
            "resultType": "complete", "tools": [{ "name": "find", "inputSchema": { "type": "object" } }],
            "ttlMs": 0, "cacheScope": "private"
        }),
        _ => json!({ "resultType": "complete", "content": [{ "type": "text", "text": "found" }] }),
    };
    seen.lock().expect("no crash holds it").push((head, method));
    let answer = json!({ "jsonrpc": "2.0", "id": body["id"], "result": result }).to_string();
    let answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
        answer.len()
    );
    let sent = visitor.write_all(answer.as_bytes()).await;
    sent.expect("the test runs");
}

#[tokio::test]
async fn it_gets_the_header_with_every_request() {
    let (server, seen) = server("x-api-key").await;
    let bench = bench();
    let offered = bench.offer(&[server], McpTools::All).await;
    assert_eq!(names(&offered), ["mcp__web__find"]);
    let about = &offered.tools[0].spec().description;
    assert_eq!(about, "The tool find of the MCP server web.");
    assert_eq!(text(call(&offered.tools[0]).await), (None, "found".into()));

    let seen = seen.lock().expect("no crash holds it");
    let methods: Vec<_> = seen.iter().map(|(_, method)| method.as_str()).collect();
    assert_eq!(methods, ["server/discover", "tools/list", "tools/call"]);
    let all_have_it = seen
        .iter()
        .all(|(head, _)| head.contains("x-api-key: secret-1"));
    assert!(all_have_it, "{seen:?}");
}

#[tokio::test]
async fn a_header_that_is_not_valid_is_named_without_its_value() {
    let (server, _) = server("x-api-key").await;
    let bench = bench();
    *bench.credentials.0.lock().expect("no crash holds it") = Ok("secret\n1".into());
    let offered = bench.offer(&[server], McpTools::All).await;
    let why = &offered.missing[0].why.0;
    assert_eq!(why, "the header \"x-api-key\" is not valid");
}

#[tokio::test]
async fn an_address_nobody_listens_at_is_missing() {
    let (mut server, _) = server("x-api-key").await;
    server.connection = McpConnection::Address {
        url: "http://127.0.0.1:1/mcp".into(),
    };
    let offered = bench().offer(&[server], McpTools::All).await;
    let why = &offered.missing[0].why.0;
    assert!(why.starts_with("it does not answer as expected"), "{why}");
}
