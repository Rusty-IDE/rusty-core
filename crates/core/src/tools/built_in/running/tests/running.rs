//! `run_command` while the model waits.

use std::time::Duration;

use serde_json::json;

use super::support::{bench, ended, printed};
use crate::{
    protocol::{Command, CommandLimits, Fact, Reason, ToolOutcome, ToolProblem},
    test_support::path,
    tools::{CommandEnd, CommandError, CommandResult},
};

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[tokio::test]
async fn a_command_runs_as_it_was_asked_for() {
    let bench = bench(Some(printed("")));
    let table = [
        (json!({ "program": "ls" }), &[][..], ".", 300),
        (
            json!({ "program": "ls", "arguments": ["-a", "b c"], "folder": "src", "time_limit_seconds": 7 }),
            &["-a", "b c"][..],
            "src",
            7,
        ),
        (
            json!({ "program": "ls", "time_limit_seconds": 9_000 }),
            &[][..],
            ".",
            1_800,
        ),
    ];
    for (arguments, words, folder, total) in table {
        bench.call("run_command", arguments).await;
        let expected = Command {
            program: "ls".into(),
            arguments: words.iter().map(|word| (*word).into()).collect(),
            folder: path(folder),
            limits: Some(CommandLimits {
                total: seconds(total),
                quiet: Some(seconds(600)),
            }),
        };
        assert_eq!(bench.ran().last(), Some(&expected));
    }
}

#[tokio::test]
async fn a_failing_command_is_an_answer() {
    let bench = bench(Some(ended(
        CommandEnd::Exited(3),
        "\u{1b}[31mno\u{1b}[0m\n",
    )));
    let arguments = json!({ "program": "make", "arguments": ["all"] });
    let expected = ToolOutcome::Done {
        text: "exit code 3\nno".into(),
        facts: vec![Fact::CommandRan {
            command: "make all".into(),
            exit: Some(3),
        }],
    };
    assert_eq!(bench.call("run_command", arguments).await, expected);
}

#[tokio::test]
async fn a_command_that_did_not_finish_says_why_and_how_far_it_got() {
    let table = [
        (CommandEnd::Killed, ToolProblem::WorkFailed, "outside"),
        (CommandEnd::TookTooLong, ToolProblem::TimedOut, "time limit"),
        (CommandEnd::WentQuiet, ToolProblem::TimedOut, "hung"),
    ];
    for (end, expected, why) in table {
        let bench = bench(Some(ended(end, "step 1")));
        let outcome = bench.call("run_command", json!({ "program": "x" })).await;
        let ToolOutcome::Failed {
            problem,
            text,
            facts,
        } = outcome
        else {
            panic!("it did not fail: {outcome:?}")
        };
        assert_eq!(problem, expected);
        assert!(text.contains(why) && text.ends_with("\nstep 1"), "{text}");
        let command = "x".into();
        assert_eq!(
            facts,
            [Fact::CommandRan {
                command,
                exit: None
            }]
        );
    }
}

#[tokio::test]
async fn a_command_that_did_not_run_says_why() {
    let refused = |why| CommandError::Refused(why);
    let table = [
        (
            refused(Some(Reason::new("not now"))),
            ToolProblem::Refused,
            "refused: not now. Do not",
        ),
        (refused(None), ToolProblem::Refused, "refused. Do not"),
        (
            CommandError::DidNotStart("x in .: not found".into()),
            ToolProblem::BadArguments,
            "x in .: not found. Check",
        ),
    ];
    for (error, expected, why) in table {
        let bench = bench(Some(Err(error)));
        let outcome = bench.call("run_command", json!({ "program": "x" })).await;
        let ToolOutcome::Failed { problem, text, .. } = outcome else {
            panic!("it did not fail: {outcome:?}")
        };
        assert_eq!(problem, expected);
        assert!(text.contains(why), "{text}");
    }
    let stopped = bench(Some(Err(CommandError::Cancelled)));
    let outcome = stopped.call("run_command", json!({ "program": "x" })).await;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: Vec::new() });
}

#[tokio::test]
async fn it_says_when_nothing_was_printed_or_not_all_was_kept() {
    let silent = bench(Some(printed(" \n")));
    let text = silent.read("run_command", json!({ "program": "x" })).await;
    assert_eq!(text, "exit code 0\nIt printed nothing.");

    let cut = bench(Some(Ok(CommandResult {
        end: CommandEnd::Exited(0),
        output: "end".into(),
        cut: 12,
    })));
    let text = cut.read("run_command", json!({ "program": "x" })).await;
    assert_eq!(
        text,
        "exit code 0\nend\n[the first 12 bytes it printed were not kept]"
    );
}
