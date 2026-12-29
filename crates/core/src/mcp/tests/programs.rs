//! Servers that are programs.

use std::{sync::Arc, time::Duration};

use super::{
    script::script_server,
    support::{a_call, bench, call, names, text, Bench},
};
use crate::{
    mcp::{connection::Connection, mcp_tool::McpTool},
    protocol::{McpTools, Reason, Ruling, Timeout, Tool, ToolOutcome, ToolProblem},
    test_support::run_scope,
};

/// A tool the script does not list, but answers.
async fn tool(bench: &Bench, name: &'static str) -> Arc<dyn Tool> {
    let connection = connection(bench).await;
    let schema: Arc<rmcp::model::JsonObject> = Arc::default();
    let tool = rmcp::model::Tool::new(name, "", schema);
    Arc::new(McpTool::new(connection, tool, Arc::default()))
}

async fn connection(bench: &Bench) -> Arc<Connection> {
    bench
        .offer(&[script_server("notes", "works")], McpTools::All)
        .await;
    bench.servers.connection("notes").await
}

#[tokio::test]
async fn it_works_in_the_project_with_its_secrets() {
    let bench = bench();
    let offered = bench
        .offer(&[script_server("notes", "works")], McpTools::All)
        .await;
    assert_eq!(names(&offered), ["mcp__notes__look", "mcp__notes__write"]);
    assert_eq!(offered.tools[1].spec().description, "Writes a note.");
    let folder = bench.folder.path().canonicalize().expect("it exists");
    let expected = format!("secret-1 in {}", folder.display());
    assert_eq!(text(call(&offered.tools[0]).await), (None, expected));
}

#[tokio::test]
async fn only_tools_that_read_are_allowed_when_nothing_may_be_written() {
    let bench = bench();
    let servers = [script_server("notes", "works")];
    let offered = bench.offer(&servers, McpTools::OnlyReading).await;
    let allowed = offered.rules.iter().map(|rule| {
        let allowed = matches!(rule.ruling, Ruling::Allowed { .. });
        (rule.tool.0.as_str(), allowed)
    });
    let expected = [("mcp__notes__look", true), ("mcp__notes__write", false)];
    assert_eq!(allowed.collect::<Vec<_>>(), expected);
}

#[tokio::test]
async fn a_refused_server_is_not_started() {
    let bench = bench();
    let refused = McpTools::Refused(Reason::new("no"));
    let offered = bench
        .offer(&[script_server("notes", "works")], refused)
        .await;
    assert!(offered.tools.is_empty() && offered.missing.is_empty());
    assert!(bench.started().is_empty());
}

#[tokio::test]
async fn one_that_does_not_work_does_not_disturb_the_others() {
    let bench = bench();
    let mut absent = script_server("absent", "works");
    absent.connection = crate::protocol::McpConnection::Program {
        program: "no-such-program".into(),
        arguments: Vec::new(),
    };
    let servers = [
        absent,
        script_server("broken", "broken"),
        script_server("notes", "works"),
    ];
    let offered = bench.offer(&servers, McpTools::All).await;
    assert_eq!(names(&offered), ["mcp__notes__look", "mcp__notes__write"]);
    let missing: Vec<_> = offered
        .missing
        .iter()
        .map(|it| (&*it.name, &it.why.0))
        .collect();
    let [("absent", absent), ("broken", broken)] = missing[..] else {
        panic!("{missing:?}");
    };
    assert!(absent.starts_with("its program does not start"), "{absent}");
    assert!(broken.ends_with("It said: [hidden] is wrong"), "{broken}");
}

#[tokio::test]
async fn it_stays_open_until_its_settings_change_or_it_breaks() {
    let bench = bench();
    let servers = [script_server("notes", "works")];
    let offer = || bench.offer(&servers, McpTools::All);
    offer().await;
    tokio::join!(offer(), offer());
    assert_eq!(bench.started().len(), 1);

    *bench.credentials.0.lock().expect("no crash holds it") = Ok("secret-2".into());
    let offered = offer().await;
    assert_eq!(bench.started().len(), 2);
    let (_, answer) = text(call(&offered.tools[0]).await);
    assert!(answer.starts_with("secret-2"), "{answer}");

    call(&tool(&bench, "die").await).await;
    let offered = offer().await;
    assert_eq!(bench.started().len(), 3);
    assert_eq!(text(call(&offered.tools[0]).await).0, None);
}

#[tokio::test]
async fn its_program_ends_with_the_connection() {
    let bench = bench();
    connection(&bench).await;
    let program = bench.started()[0].clone();
    let runs = || {
        let looked = std::process::Command::new("kill")
            .args(["-0", &program])
            .output();
        looked.expect("the system has it").status.success()
    };
    assert!(runs());
    drop(bench.servers);
    for _ in 0..100 {
        if !runs() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("it still runs");
}

#[tokio::test]
async fn every_kind_of_answer_becomes_text() {
    let bench = bench();
    let failed = Some(ToolProblem::WorkFailed);
    let table = [
        (
            "picture",
            None,
            "[a picture (image/png), which cannot be shown]",
        ),
        ("data", None, "{\n  \"open\": 3\n}"),
        ("fail", failed, "no such issue"),
        (
            "refuse",
            failed,
            "The server refused the call: the key is missing",
        ),
    ];
    for (name, problem, expected) in table {
        let answer = text(call(&tool(&bench, name).await).await);
        assert_eq!(answer, (problem, expected.into()), "{name}");
    }
    let (_, long) = text(call(&tool(&bench, "long").await).await);
    assert!(long.len() < 17_000 && long.contains("read_output 1 has all of it"));
}

#[tokio::test]
async fn a_call_that_breaks_off_is_not_repeated() {
    let bench = bench();
    let (problem, answer) = text(call(&tool(&bench, "die").await).await);
    assert_eq!(problem, Some(ToolProblem::Interrupted), "{answer}");
    assert!(answer.contains("Nobody knows whether it did the work"));
    assert_eq!(bench.started().len(), 1);
}

/// The toolbox ends a call that is out of time in the same way.
#[tokio::test]
async fn a_call_without_an_answer_can_be_stopped() {
    let bench = bench();
    let (waiting, scope) = (tool(&bench, "wait").await, run_scope());
    assert_eq!(
        waiting.spec().timeout,
        Timeout::After(Duration::from_secs(5))
    );
    let stop = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        scope.cancel.cancel();
    };
    let (outcome, ()) = tokio::join!(waiting.run(a_call(), &scope), stop);
    assert!(
        matches!(outcome, ToolOutcome::Stopped { .. }),
        "{outcome:?}"
    );

    let (_, answer) = text(call(&tool(&bench, "data").await).await);
    assert!(answer.contains("open"), "{answer}");
    assert_eq!(bench.started().len(), 1, "the server is still in use");
}
