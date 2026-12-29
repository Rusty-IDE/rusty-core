//! Messages, background jobs, and finish checks.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::support::{
    bench, calls, changed, done, done_with, from_user, message, reply, says, start_job, Bench, Turn,
};
use crate::{
    protocol::{
        CheckName, CheckResult, JobId, JobInfo, JobKind, MessageId, Reason, RunEvent, RunOutcome,
        RunScope, StopReason,
    },
    run::{FinishCheck, Inbox, InboxMessage, InboxSender, WorkDone},
};

/// The user sends this while the model answers.
fn says_while(text: &str, app: &InboxSender, sent: InboxMessage) -> Turn {
    let (reply, app) = (reply(text, &[], StopReason::Finished), app.clone());
    Box::new(move |_: &RunScope| {
        app.try_send(sent).expect("there is room");
        Ok(reply)
    })
}

#[tokio::test(start_paused = true)]
async fn a_message_during_the_run_gets_an_answer() {
    let bench = bench();
    let first = says_while("Done.", &bench.app, from_user(7, "and b"));
    let seen = bench.run(vec![first, says("Also b.")]).await;
    assert_eq!(
        seen.told(),
        ["reply: Done.", "user: and b", "reply: Also b."]
    );
    let read = RunEvent::MessageRead(MessageId(Uuid::from_u128(7)));
    assert!(seen.events.contains(&read));
    assert_eq!(seen.end.answer, "Also b.");
}

#[tokio::test(start_paused = true)]
async fn a_message_that_was_not_read_is_given_back() {
    let bench = bench();
    let (app, cancel) = (bench.app.clone(), bench.scope.cancel.clone());
    let late = bench.app.clone();
    let turn: Turn = Box::new(move |_: &RunScope| {
        app.try_send(from_user(7, "wait")).expect("there is room");
        cancel.cancel();
        Ok(reply("Half", &[], StopReason::Stopped))
    });
    let seen = bench.run(vec![turn]).await;
    let returned = vec![(MessageId(Uuid::from_u128(7)), message("wait"))];
    let last = [
        RunEvent::MessagesReturned(returned),
        RunEvent::Finished(RunOutcome::Cancelled),
    ];
    assert!(seen.events.ends_with(&last), "{:?}", seen.events);
    assert!(late.send(from_user(8, "late")).await.is_err());
}

#[tokio::test(start_paused = true)]
async fn it_waits_for_a_job_that_ends_and_reads_the_result() {
    let bench = bench();
    let end = start_job(&bench, "tests", JobKind::Ends);
    let run = bench.run(vec![calls(&["edit", "edit"]), says("Done?"), says("Done.")]);
    let job = async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        end.send(done_with("all passed", vec![changed("a.rs")]))
            .expect("it is running");
    };
    let (seen, ()) = tokio::join!(run, job);
    let told = ["reply: Done?", "job tests: all passed", "reply: Done."];
    assert_eq!(seen.told()[3..], told);
    assert_eq!(seen.end.facts, [changed("a.rs")]);
    let info = JobInfo {
        job: JobId(1),
        label: "tests".into(),
        kind: JobKind::Ends,
    };
    let started = RunEvent::JobStarted(info);
    assert_eq!(
        seen.events
            .iter()
            .filter(|event| **event == started)
            .count(),
        1
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_that_takes_too_long_is_stopped() {
    let bench = bench();
    let _end = start_job(&bench, "tests", JobKind::Ends);
    let start = tokio::time::Instant::now();
    let seen = bench.run(vec![says("Done?"), says("Done.")]).await;
    assert_eq!(start.elapsed().as_secs(), 30 * 60);
    let told = seen.told();
    assert!(
        told[1].starts_with("advice jobs: Background jobs were stopped"),
        "{told:?}"
    );
    assert_eq!(told[2..], ["job tests: stopped", "reply: Done."]);
}

#[tokio::test(start_paused = true)]
async fn a_message_ends_the_wait_for_a_job() {
    let bench = bench();
    let _end = start_job(&bench, "tests", JobKind::Ends);
    let (app, cancel) = (bench.app.clone(), bench.scope.cancel.clone());
    let user = async {
        tokio::time::sleep(Duration::from_secs(5)).await;
        app.send(from_user(7, "stop waiting"))
            .await
            .expect("it is running");
        tokio::time::sleep(Duration::from_secs(5)).await;
        cancel.cancel();
    };
    let (seen, ()) = tokio::join!(bench.run(vec![says("Done?"), says("Fine.")]), user);
    assert_eq!(seen.end.outcome, RunOutcome::Cancelled);
    // What the job did until it was stopped is known to the next run.
    let told = [
        "reply: Done?",
        "user: stop waiting",
        "reply: Fine.",
        "job tests: stopped",
    ];
    assert_eq!(seen.told(), told);
    assert_eq!(seen.end.facts, [changed("by-job")]);
}

#[tokio::test(start_paused = true)]
async fn a_server_does_not_hold_up_the_end_and_is_stopped() {
    let bench = bench();
    let _end = start_job(&bench, "server", JobKind::UntilStopped);
    let start = tokio::time::Instant::now();
    let seen = bench.run(vec![says("Done.")]).await;
    assert_eq!(start.elapsed(), Duration::ZERO);
    assert_eq!(seen.told(), ["reply: Done.", "job server: stopped"]);
}

/// Gives one result after the other, and keeps what it was shown.
struct Results {
    name: CheckName,
    results: Mutex<Vec<CheckResult>>,
    answers: Mutex<Vec<String>>,
    /// How many requests there were at the last check.
    requests: Mutex<usize>,
}

#[async_trait]
impl FinishCheck for Results {
    fn name(&self) -> &CheckName {
        &self.name
    }

    fn applies(&self, _: &WorkDone<'_>) -> bool {
        !self.results.lock().expect("no test panics here").is_empty()
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let mut answers = self.answers.lock().expect("no test panics here");
        answers.push(work.answer.into());
        *self.requests.lock().expect("no test panics here") = work.requests.len();
        self.results.lock().expect("no test panics here").remove(0)
    }
}

fn with_results(results: Vec<CheckResult>) -> (Bench, Arc<Results>) {
    let check = Arc::new(Results {
        name: CheckName("proof".into()),
        results: Mutex::new(results),
        answers: Mutex::default(),
        requests: Mutex::default(),
    });
    let mut bench = bench();
    bench.checks = vec![check.clone()];
    (bench, check)
}

fn not_finished() -> CheckResult {
    CheckResult::NotFinished {
        text: "b is missing".into(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_check_that_does_not_pass_sends_the_agent_back() {
    let (bench, check) = with_results(vec![not_finished(), CheckResult::Passed]);
    let seen = bench.run(vec![says("Done."), says("Now it is.")]).await;
    let told = [
        "reply: Done.",
        "advice proof: b is missing",
        "reply: Now it is.",
    ];
    assert_eq!(seen.told(), told);
    assert_eq!(
        seen.end.outcome,
        RunOutcome::Completed {
            not_passed: Vec::new()
        }
    );
    let answers = check.answers.lock().expect("no test panics here");
    assert_eq!(*answers, ["Done.", "Now it is."]);
}

#[tokio::test(start_paused = true)]
async fn a_check_that_could_not_run_does_not_send_it_back() {
    let broken = CheckResult::CouldNotRun(Reason::new("no program"));
    let (bench, _) = with_results(vec![broken]);
    let seen = bench.run(vec![says("Done.")]).await;
    assert_eq!(
        seen.end.outcome,
        RunOutcome::Completed {
            not_passed: Vec::new()
        }
    );
    assert!(seen
        .events
        .iter()
        .any(|event| matches!(event, RunEvent::FinishChecked(_))));
}

#[tokio::test(start_paused = true)]
async fn an_agent_that_stands_still_gets_three_rounds() {
    let (bench, _) = with_results(vec![not_finished(); 4]);
    let seen = bench.run((0..4).map(|_| says("Done.")).collect()).await;
    let not_passed = vec![CheckName("proof".into())];
    assert_eq!(seen.end.outcome, RunOutcome::Completed { not_passed });
}

#[tokio::test(start_paused = true)]
async fn an_agent_that_moves_on_gets_twenty_more() {
    let (mut bench, check) = with_results(vec![not_finished(); 24]);
    bench.work = Box::new(|call, _| match call.tool.0.as_str() {
        "edit" | "write" => done_with("changed", vec![changed("a.rs")]),
        _ => done("nothing"),
    });
    // In turn, because the same change again and again would be a circle.
    let round = |number: usize| [calls(&[["edit", "write"][number % 2]]), says("Done.")];
    let seen = bench.run((0..24).flat_map(round).collect()).await;
    let not_passed = vec![CheckName("proof".into())];
    assert_eq!(seen.end.outcome, RunOutcome::Completed { not_passed });
    assert_eq!(check.answers.lock().expect("no test panics here").len(), 24);
}

#[tokio::test(start_paused = true)]
async fn an_agent_that_stops_moving_on_gets_no_more() {
    let (mut bench, check) = with_results(vec![not_finished(); 24]);
    bench.work = Box::new(|_, _| done_with("changed", vec![changed("a.rs")]));
    let mut turns = vec![calls(&["edit"])];
    turns.extend((0..4).map(|_| says("Done.")));
    bench.run(turns).await;
    let answers = check.answers.lock().expect("no test panics here");
    assert_eq!(answers.len(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_check_that_does_not_apply_is_not_asked() {
    let (bench, check) = with_results(Vec::new());
    let seen = bench.run(vec![says("Done.")]).await;
    assert!(check
        .answers
        .lock()
        .expect("no test panics here")
        .is_empty());
    let checked = |event: &RunEvent| matches!(event, RunEvent::FinishChecked(_));
    assert!(!seen.events.iter().any(checked));
}

#[tokio::test(start_paused = true)]
async fn a_check_sees_every_request() {
    let (bench, check) = with_results(vec![CheckResult::Passed]);
    let first = says_while("Done.", &bench.app, from_user(7, "and b"));
    bench.run(vec![first, says("Also b.")]).await;
    assert_eq!(*check.requests.lock().expect("no test panics here"), 2);
}

#[tokio::test]
async fn a_closed_inbox_refuses_messages_and_keeps_what_was_sent() {
    let (app, from_app) = mpsc::channel(10);
    let (_jobs, from_jobs) = mpsc::channel(10);
    let mut inbox = Inbox::new(from_app, from_jobs);
    app.try_send(from_user(7, "in time"))
        .expect("there is room");
    inbox.close();
    assert!(app.try_send(from_user(8, "late")).is_err());
    assert_eq!(inbox.take_messages().len(), 1);
}
