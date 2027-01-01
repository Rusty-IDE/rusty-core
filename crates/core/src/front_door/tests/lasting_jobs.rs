//! Background jobs that go on after the run that started them.

use std::sync::Mutex;

use serde_json::{json, Value};

use super::support::{bench, bench_with, change, request, Bench, Turn, User, CHAT};
use crate::{
    front_door::SettleError,
    protocol::{
        Action, AnsweredBy, Approval, ApprovalAnswer, Entry, JobId, JobInfo, RunEvent, ToolOutcome,
    },
    tools::{Decisions, LastingJob, Told},
};

/// Asks for a word and ends with it.
fn asks_for_a_word() -> Turn {
    let script = "echo ready; read word; echo got $word";
    start(json!({ "program": "sh", "arguments": ["-c", script], "takes_input": true }))
}

fn start(mut arguments: Value) -> Turn {
    arguments["background"] = "goes_on".into();
    Turn::Call("run_command", arguments)
}

fn look(arguments: Value) -> Turn {
    Turn::Call("background_job", arguments)
}

/// The job that a run started.
fn job(bench: &Bench, events: &[RunEvent]) -> LastingJob {
    let started = events.iter().find_map(|event| {
        if let RunEvent::JobStarted(info) = event {
            Some(info.job)
        } else {
            None
        }
    });
    let number = started.expect("one was started");
    let job = bench.core.lasting_jobs().find(number);
    job.expect("it goes on")
}

fn results(events: &[RunEvent]) -> Vec<(&JobInfo, String)> {
    let results = events.iter().filter_map(|event| {
        if let RunEvent::JobFinished(result) = event {
            Some((&result.info, text(&result.outcome)))
        } else {
            None
        }
    });
    results.collect()
}

fn text(outcome: &ToolOutcome) -> String {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text.clone(),
        ToolOutcome::Stopped { .. } => "stopped".into(),
    }
}

/// What the tools answered in the chat.
async fn answers(bench: &Bench) -> Vec<String> {
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let answers = chat.entries.iter().filter_map(|saved| {
        if let Entry::ToolResult { outcome, .. } = &saved.entry {
            Some(text(outcome))
        } else {
            None
        }
    });
    answers.collect()
}

#[tokio::test]
async fn a_job_outlives_its_run_and_the_next_one_goes_on_with_it() {
    let bench = bench(vec![
        asks_for_a_word(),
        look(json!({ "job": 1, "until_text": "ready" })),
        Turn::Say("it runs"),
        look(json!({ "job": 1, "type_line": "tea", "until_text": "got tea" })),
        Turn::Say("done"),
        Turn::Say("and done again"),
    ]);
    let first = bench.run(request("start it")).await;
    let said = answers(&bench).await;
    assert!(said[0].contains("It goes on after your reply"), "{said:?}");
    assert!(said[1].starts_with("It printed \"ready\"."), "{said:?}");
    let job = job(&bench, &first);
    assert_eq!(results(&first), []);
    assert_eq!(job.printed(), "ready\n");

    let second = bench.run(request("type tea")).await;
    let (outcome, told) = job.ended().await;
    assert_eq!(told, Told::TheRun);
    assert!(text(&outcome).ends_with("got tea"), "{outcome:?}");
    assert_eq!(results(&second), [(job.info(), text(&outcome))]);
    let started = |event: &RunEvent| matches!(event, RunEvent::JobStarted(_));
    assert!(!second.iter().any(started), "the run before told it");
    // The run that started it is over, so the question about the line belongs to this one.
    let asked = |event: &RunEvent| {
        matches!(event, RunEvent::ApprovalAnswered { request, .. }
            if matches!(request.action, Action::TypeLine { .. }))
    };
    assert!(second.iter().any(asked));
}

#[tokio::test]
async fn a_result_waits_for_the_next_message() {
    let bench = bench(vec![
        start(json!({ "program": "sh", "arguments": ["-c", "sleep 0.3; echo built"] })),
        Turn::Say("it runs"),
        Turn::Say("it worked"),
        Turn::Say("nothing new"),
    ]);
    let first = bench.run(request("build")).await;
    let job = job(&bench, &first);
    assert_eq!(job.ended().await.1, Told::Nobody);
    let second = bench.run(request("and?")).await;
    let expected = (job.info(), "exit code 0\nbuilt".to_owned());
    assert_eq!(results(&second), [expected]);
    let third = bench.run(request("and now?")).await;
    assert_eq!(results(&third), [], "it is told once");
}

#[tokio::test]
async fn nothing_is_undone_while_a_job_may_change_files() {
    let bench = bench(vec![change(), asks_for_a_word(), Turn::Say("it runs")]);
    let job = job(&bench, &bench.run(request("start it")).await);
    let nothing = Decisions::new();
    let undone = bench.core.undo_changes(CHAT, &nothing).await;
    assert_eq!(undone, Err(SettleError::JobWorks));
    job.stop();
    assert_eq!(text(&job.ended().await.0), "stopped");
    let undone = bench.core.undo_changes(CHAT, &nothing).await;
    assert_eq!(undone, Ok(()));
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));
}

#[tokio::test]
async fn a_deleted_chat_and_a_closed_project_leave_nothing_running() {
    let bench = bench(vec![
        asks_for_a_word(),
        Turn::Say("it runs"),
        asks_for_a_word(),
        Turn::Say("it runs"),
    ]);
    let of_chat = job(&bench, &bench.run(request("start it")).await);
    bench.core.delete_chat(CHAT).await.expect("no run works");
    assert_eq!(text(&of_chat.ended().await.0), "stopped");
    assert!(bench.core.lasting_jobs().find(JobId(1)).is_none());

    let other = job(&bench, &bench.run(request("start it")).await);
    bench.core.lasting_jobs().end().await;
    assert_eq!(text(&other.ended().await.0), "stopped");
}

#[tokio::test]
async fn a_refused_command_is_told_before_the_run_goes_on() {
    let refused = ApprovalAnswer {
        approval: Approval::Refused(None),
        by: AnsweredBy::User,
    };
    let user = User {
        answers: Mutex::new([refused].into()),
        ..User::default()
    };
    let bench = bench_with(
        user,
        vec![asks_for_a_word(), Turn::Say("a pity"), Turn::Say("ok")],
    );
    bench.run(request("start it")).await;
    let said = answers(&bench).await;
    assert!(said[0].starts_with("The command was refused"), "{said:?}");
}
