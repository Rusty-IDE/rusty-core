//! Opening, typing, waiting and closing, with scripts.

use std::time::{Duration, Instant};

use serde_json::json;

use super::{bench, open};
use crate::protocol::{Action, Approval, Fact, Reason, Risk, ToolOutcome};

/// Answers each line. `run` takes a second and `quit` ends it.
const JDB: &str = r#"printf 'Initializing\n> '
while read -r line; do
  case $line in
    run) printf '> '; sleep 1; printf '\nBreakpoint hit\n\nmain[1] ' ;;
    quit) echo bye; exit 0 ;;
    *) printf 'did %s\nmain[1] ' "$line" ;;
  esac
done"#;

#[tokio::test]
async fn lines_are_typed_one_after_another_and_it_stays_open() {
    let bench = bench(Approval::Once);
    bench.script("jdb", JDB);
    let text = bench
        .done(json!({ "open": open("./jdb", &["App"]), "say": ["stop", "run"] }))
        .await;
    assert!(text.starts_with("[jdb: stop at"), "{text}");
    let rest = text.split_once("]\n").expect("the commands come first").1;
    let expected =
        "Initializing\n>\n<< stop\ndid stop\nmain[1]\n<< run\n> \nBreakpoint hit\n\nmain[1]";
    assert_eq!(rest, expected);
    assert!(bench.is_open());
    // Only opening it was asked about.
    assert_eq!(bench.asked().len(), 1);
    assert!(matches!(bench.asked()[0].action, Action::RunCommand(_)));
}

#[tokio::test]
async fn a_program_that_runs_on_is_told_and_can_be_waited_for() {
    let bench = bench(Approval::Once);
    bench.script("jdb", &JDB.replace("sleep 1", "sleep 2"));
    let start = Instant::now();
    let arguments =
        json!({ "open": open("./jdb", &[]), "say": ["run", "where"], "wait_seconds": 1 });
    let text = bench.done(arguments).await;
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(
        text.contains("No complete answer yet") && text.ends_with("[Not typed: where]"),
        "{text}"
    );
    let text = bench.done(json!({})).await;
    assert_eq!(text, "\nBreakpoint hit\n\nmain[1]");
}

#[tokio::test]
async fn what_came_in_between_is_shown_before_the_next_line() {
    let bench = bench(Approval::Once);
    bench.script("jdb", JDB);
    let arguments = json!({ "open": open("./jdb", &[]), "say": ["run"], "wait_seconds": 0 });
    bench.done(arguments).await;
    bench.done(json!({ "say": [], "wait_seconds": 1 })).await;
    bench
        .done(json!({ "say": ["run"], "wait_seconds": 0 }))
        .await;
    tokio::time::sleep(Duration::from_millis(1300)).await;
    let text = bench.done(json!({ "say": ["where"] })).await;
    let (before, after) = text.split_once("<< where").expect("it was typed");
    assert!(
        before.contains("Breakpoint hit") && after.contains("did where"),
        "{text}"
    );
}

#[tokio::test]
async fn it_can_end_by_itself_and_be_opened_again() {
    let mut bench = bench(Approval::Once);
    bench.script("jdb", JDB);
    let first = json!({ "open": open("./jdb", &[]), "say": ["quit", "where"] });
    let text = bench.done(first.clone()).await;
    assert!(
        text.ends_with("bye\n[The debugger has ended.]\n[Not typed: where]"),
        "{text}"
    );
    let ended = bench.ended.recv().await.expect("it was a job").outcome;
    let command = "./jdb".into();
    let ran = Fact::CommandRan {
        command,
        exit: Some(0),
    };
    assert_eq!(ended.facts(), [ran]);
    assert!(bench
        .failed(json!({ "say": ["where"] }))
        .await
        .starts_with("No debugger is open"));
    bench.done(first).await;
}

#[tokio::test]
async fn closing_and_the_end_of_the_run_stop_it() {
    let bench = bench(Approval::Once);
    bench.script("jdb", JDB);
    bench.done(json!({ "open": open("./jdb", &[]) })).await;
    let twice = bench.failed(json!({ "open": open("./jdb", &[]) })).await;
    assert!(twice.starts_with("./jdb is open already"), "{twice}");
    bench.done(json!({ "close": true })).await;
    assert!(!bench.is_open());

    bench.done(json!({ "open": open("./jdb", &[]) })).await;
    bench.scope.cancel.cancel();
    let outcome = bench.call(json!({ "say": ["where"] })).await;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: Vec::new() });
    for _ in 0..50 {
        if !bench.is_open() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("it still runs");
}

#[tokio::test]
async fn a_refused_or_missing_debugger_is_told_at_once() {
    let why = Reason::new("not now");
    let bench = super::bench(Approval::Refused(Some(why)));
    bench.script("jdb", "touch started");
    let text = bench.failed(json!({ "open": open("./jdb", &[]) })).await;
    assert!(text.contains("The command was refused: not now"), "{text}");
    assert!(!bench.folder.path().join("started").exists());

    let bench = super::bench(Approval::Once);
    let text = bench
        .failed(json!({ "open": open("no-such-program", &[]) }))
        .await;
    assert!(text.contains("could not start"), "{text}");
}

/// It could be a shell, so every line is a command of its own.
#[tokio::test]
async fn each_line_for_an_unknown_program_is_asked_about() {
    let bench = bench(Approval::Once);
    bench.script(
        "tool",
        "echo ready; while read -r line; do echo \"did $line\"; done",
    );
    let text = bench
        .done(json!({ "open": open("./tool", &["-i"]), "say": ["one"] }))
        .await;
    assert_eq!(text, "ready\n<< one\ndid one");
    let asked = bench.asked();
    let line = Action::TypeLine {
        program: "./tool -i".into(),
        line: "one".into(),
    };
    assert_eq!(asked.len(), 2);
    assert_eq!((&asked[1].action, asked[1].risk), (&line, Risk::Elevated));
    assert_eq!(asked[1].grant, None);
}

/// Without a terminal, this one never asks for a line.
#[tokio::test]
async fn a_debugger_that_opens_silently_gets_its_lines() {
    let bench = bench(Approval::Once);
    bench.script(
        "netcoredbg",
        "while read -r line; do sleep 0.2; echo \"did $line\"; done",
    );
    let text = bench
        .done(json!({ "open": open("./netcoredbg", &[]), "say": ["break", "run"] }))
        .await;
    assert!(
        text.ends_with("<< break\ndid break\n<< run\ndid run"),
        "{text}"
    );
    assert_eq!(bench.asked().len(), 1, "it is known");
}

#[tokio::test]
async fn the_debugger_of_php_is_known_by_its_prompt() {
    let bench = bench(Approval::Once);
    bench.script(
        "phpdbg",
        "printf 'prompt> '; while read -r line; do echo; sleep 1; printf '[did %s]\\nprompt> ' \"$line\"; done",
    );
    let text = bench
        .done(json!({ "open": open("./phpdbg", &["-q", "a.php"]), "say": ["run"] }))
        .await;
    assert!(text.ends_with("<< run\n\n[did run]\nprompt>"), "{text}");
}
