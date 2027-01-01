//! Running things often, with small scripts of the shell.

use std::sync::Arc;

use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::Repeat;
use crate::{
    protocol::{Approval, CallId, Fact, RunScope, ToolOutcome},
    test_support::{new_folder, run_scope, Answers},
    tools::{AskingCommands, BackgroundJobs, LocalCommands, TypedTool},
};

/// Fails in every third run, each time with another number.
const SOMETIMES: &str = "echo x >> runs; n=$(($(wc -l < runs))); [ $((n % 3)) -ne 0 ] || { echo \"lost order $n\"; exit 1; }";

struct Bench {
    _folder: TempDir,
    answers: Arc<Answers>,
    scope: RunScope,
    tool: Repeat,
}

fn bench() -> Bench {
    let (folder, scope) = (new_folder(), run_scope());
    let (sender, _) = mpsc::channel(10);
    let answers = Arc::new(Answers::new(Approval::Once));
    let real = Arc::new(LocalCommands::new(folder.path().into(), None));
    let commands = Arc::new(AskingCommands::new(real, answers.clone()));
    let jobs = Arc::new(BackgroundJobs::new(
        scope.clone(),
        sender,
        Default::default(),
    ));
    Bench {
        _folder: folder,
        answers,
        scope: scope.for_call(CallId("1".into()), Vec::new()),
        tool: Repeat::new(commands, Arc::default(), jobs),
    }
}

impl Bench {
    async fn call(&self, arguments: Value) -> ToolOutcome {
        let arguments = serde_json::from_value(arguments).expect("they are correct");
        self.tool.run(arguments, &self.scope).await
    }

    async fn read(&self, arguments: Value) -> String {
        let outcome = self.call(arguments).await;
        let ToolOutcome::Done { text, .. } = outcome else {
            panic!("{outcome:?}");
        };
        text
    }
}

fn shell(script: &str) -> Value {
    json!({ "program": "sh", "arguments": ["-c", script] })
}

#[tokio::test]
async fn failures_are_counted_and_each_kind_is_shown_once() {
    let bench = bench();
    let outcome = bench
        .call(json!({ "run": shell(SOMETIMES), "times": 9, "keep_going": true }))
        .await;
    let ToolOutcome::Done { text, facts } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(text.contains("6 of 9 runs passed, 3 failed."), "{text}");
    assert!(text.contains("8 runs in a row have to pass"), "{text}");
    assert!(
        text.ends_with("Failure 1, 3 times, first in run 3:\nexit code 1\nlost order 3"),
        "{text}"
    );
    assert!(
        matches!(&facts[..], [Fact::CommandRan { exit: Some(1), .. }]),
        "{facts:?}"
    );
    assert_eq!(bench.answers.asked().len(), 1, "one yes is for all runs");
}

#[tokio::test]
async fn the_first_failure_ends_it_when_nothing_else_is_said() {
    let text = bench().read(json!({ "run": shell(SOMETIMES) })).await;
    assert!(text.contains("2 of 3 runs passed, 1 failed."), "{text}");
}

#[tokio::test]
async fn luck_is_not_taken_for_a_proof() {
    let text = bench()
        .read(json!({ "run": shell("true"), "times": 10 }))
        .await;
    assert!(text.contains("10 of 10 runs passed"), "{text}");
    assert!(text.contains("less than 26 of 100 runs"), "{text}");
    let text = bench()
        .read(json!({ "run": shell("exit 2"), "times": 2, "keep_going": true }))
        .await;
    assert!(text.contains("It always fails"), "{text}");
}

#[tokio::test]
async fn a_run_that_hangs_is_a_failure() {
    let text = bench()
        .read(json!({ "run": shell("sleep 20"), "time_limit_seconds": 1 }))
        .await;
    assert!(text.contains("0 of 1 runs passed, 1 failed."), "{text}");
    assert!(text.contains("reached its time limit"), "{text}");
}

#[tokio::test]
async fn two_ways_are_compared() {
    let text = bench()
        .read(json!({ "run": shell("sleep 0.15"), "against": shell("sleep 0.01"), "times": 4 }))
        .await;
    assert!(text.contains("4 of 4 runs passed"), "{text}");
    assert!(text.contains("\n\nsh -c sleep 0.01 is "), "{text}");
    assert!(text.ends_with(" times as fast."), "{text}");
}

#[tokio::test]
async fn what_does_not_start_is_not_tried_again() {
    let bench = bench();
    let outcome = bench
        .call(json!({ "run": { "program": "no-such-program" } }))
        .await;
    assert!(matches!(outcome, ToolOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(bench.answers.asked().len(), 1);
}
