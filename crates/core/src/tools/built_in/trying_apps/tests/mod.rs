//! Starting an app and sending it requests, with a small server in the place of the app.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::mpsc,
};

use super::RunApp;
use crate::{
    protocol::{AppTriedBy, CallId, Command, Fact, Jobs, LiveEvent, RunScope, ToolOutcome},
    test_support::run_scope,
    tools::{BackgroundJobs, CommandEnd, CommandError, CommandResult, Commands, Talk, TypedTool},
};

/// Starts a server that prints each request and sends it back. `crash` ends at once, and `slow` never listens.
struct Servers;

#[async_trait]
impl Commands for Servers {
    async fn run(&self, _: Command, _: &RunScope) -> Result<CommandResult, CommandError> {
        panic!("an app stays open")
    }

    async fn talk(
        &self,
        command: Command,
        talk: Talk,
        scope: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        print(scope, "starting\n");
        talk.printed.send_modify(|printed| printed.started = true);
        if command.program == "crash" {
            return Ok(CommandResult {
                end: CommandEnd::Exited(1),
                output: "no database".into(),
                cut: 0,
            });
        }
        let serve = async {
            if command.program == "serve" {
                serve(&command.arguments[0], scope).await;
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            () = serve => unreachable!("it never ends"),
            () = scope.cancel.cancelled() => Err(CommandError::Cancelled),
        }
    }
}

fn print(scope: &RunScope, text: &str) {
    let (call, text) = (CallId("call-1".into()), text.into());
    scope.live.send(LiveEvent::ToolOutput { call, text });
}

async fn serve(port: &str, scope: &RunScope) {
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).await;
    let listener = listener.expect("the port is free");
    loop {
        let (mut stream, _) = listener.accept().await.expect("somebody connects");
        let mut request = vec![0; 4_096];
        let size = stream.read(&mut request).await.expect("it is open");
        if size == 0 {
            continue;
        }
        let request = String::from_utf8_lossy(&request[..size]).into_owned();
        let first = request.lines().next().unwrap_or_default();
        print(scope, &format!("got {first}\n"));
        if first.contains("/silent") {
            continue;
        }
        let status = if first.contains("/broken") {
            "500 Internal Server Error"
        } else {
            "302 Found"
        };
        let answer = format!(
            "HTTP/1.1 {status}\r\nlocation: http://example.com/\r\nx-other: 1\r\ncontent-length: {}\r\nconnection: \
             close\r\n\r\n{request}",
            request.len()
        );
        stream
            .write_all(answer.as_bytes())
            .await
            .expect("it is open");
    }
}

struct Bench {
    tool: RunApp,
    jobs: Arc<dyn Jobs>,
    scope: RunScope,
}

fn bench() -> Bench {
    let scope = run_scope();
    let (sender, _) = mpsc::channel(10);
    let jobs = BackgroundJobs::new(scope.clone(), sender, Default::default());
    let jobs: Arc<dyn Jobs> = Arc::new(jobs);
    Bench {
        tool: RunApp::new(Arc::new(Servers), Arc::default(), jobs.clone()),
        jobs,
        scope,
    }
}

impl Bench {
    async fn run(&self, arguments: Value) -> ToolOutcome {
        let arguments = serde_json::from_value(arguments).expect("they are correct");
        self.tool.run(arguments, &self.scope).await
    }

    async fn read(&self, arguments: Value) -> String {
        match self.run(arguments).await {
            ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
            ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
        }
    }
}

async fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await;
    let address = listener.and_then(|listener| listener.local_addr());
    address.expect("a port is free").port()
}

#[tokio::test]
async fn the_app_is_started_tried_and_started_again() {
    let bench = bench();
    let port = free_port().await;
    let start = json!({ "program": "serve", "arguments": [port.to_string()], "port": port });
    let post =
        json!({ "method": "POST", "path": "/users?a=1", "headers": { "X-Me": "1" }, "body": "{}" });
    let text = bench
        .read(json!({ "start": start, "requests": [post] }))
        .await;
    assert!(
        text.starts_with(&format!("The app runs as job 1: serve {port}\n\n")),
        "{text}"
    );
    assert!(text.contains("POST /users?a=1: 302 Found ("), "{text}");
    assert!(text.contains("\nlocation: http://example.com/\n"), "{text}");
    assert!(!text.contains("x-other"), "{text}");
    assert!(text.contains("x-me: 1"), "{text}");
    assert!(text.contains("application/json"), "{text}");
    assert!(
        text.ends_with("It printed meanwhile:\nstarting\ngot POST /users?a=1 HTTP/1.1"),
        "{text}"
    );

    let text = bench.read(json!({ "requests": [{ "path": "b" }] })).await;
    assert!(
        text.ends_with("It printed meanwhile:\ngot GET /b HTTP/1.1"),
        "{text}"
    );

    let text = bench.read(json!({ "start": start })).await;
    assert!(text.starts_with("The app runs as job 2"), "{text}");
    assert_eq!(bench.jobs.running().len(), 1);
}

#[tokio::test]
async fn only_an_app_that_answers_as_it_should_was_tried() {
    let bench = bench();
    let port = free_port().await;
    let start = json!({ "program": "serve", "arguments": [port.to_string()], "port": port });
    let started = bench.run(json!({ "start": start })).await;
    assert!(started.facts().is_empty(), "{started:?}");
    for (paths, counts) in [
        (vec!["/"], true),
        (vec!["/", "/broken"], false),
        (vec!["/silent", "/"], false),
    ] {
        let requests: Vec<_> = paths.iter().map(|path| json!({ "path": path })).collect();
        let outcome = bench.run(json!({ "requests": requests })).await;
        let tried = Fact::AppTried {
            by: AppTriedBy::Requests,
        };
        assert_eq!(outcome.facts().contains(&tried), counts, "{outcome:?}");
    }
}

#[tokio::test]
async fn a_port_of_another_program_is_never_reached() {
    let bench = bench();
    let other = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port is free");
    let port = other.local_addr().expect("it has one").port();
    let start = json!({ "program": "serve", "arguments": [port.to_string()], "port": port });
    let text = bench.read(json!({ "start": start })).await;
    assert!(
        text.starts_with(&format!("Another program uses port {port} already")),
        "{text}"
    );
    let text = bench.read(json!({ "requests": [{ "path": "/" }] })).await;
    assert!(text.starts_with("No such app runs."), "{text}");
    assert!(bench.jobs.running().is_empty());
}

#[tokio::test]
async fn an_app_that_does_not_become_ready_says_why() {
    let bench = bench();
    let text = bench
        .read(json!({ "start": { "program": "crash", "ready_text": "ready" } }))
        .await;
    assert!(
        text.starts_with("The app ended before it was ready."),
        "{text}"
    );
    let slow = json!({ "program": "slow", "ready_text": "ready", "wait_seconds": 0 });
    let text = bench.read(json!({ "start": slow })).await;
    assert!(
        text.ends_with("was not ready after 0 seconds. It printed:\nstarting"),
        "{text}"
    );
    let text = bench
        .read(json!({ "start": { "program": "slow", "ready_text": "start" } }))
        .await;
    assert!(text.contains("The app runs as job 3"), "{text}");
    let text = bench
        .read(json!({ "start": { "program": "slow" }, "requests": [{ "path": "/" }] }))
        .await;
    assert!(text.starts_with("Requests need the port"), "{text}");
}
