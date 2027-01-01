//! From a request to an answer.

use std::time::Duration;

use super::support::{bench, calls, changed, done, done_with, ends_with, says, Seen};
use crate::{
    protocol::{
        ContextError, Effort, Fact, Reason, RunEvent, RunOutcome, StopReason, StoreError, Usage,
    },
    run::RunEnd,
    test_support::fake_browser::picture,
};

const DONE: RunOutcome = RunOutcome::Completed {
    not_passed: Vec::new(),
};

fn failed(why: &str) -> RunOutcome {
    RunOutcome::Failed(Reason::new(why))
}

#[tokio::test(start_paused = true)]
async fn it_works_until_the_model_answers() {
    let mut bench = bench();
    bench.work = Box::new(|_, _| done_with("changed", vec![changed("a.rs")]));
    let turns = vec![
        ends_with("Let me see.", &["edit"], StopReason::ToolCalls),
        says("Done."),
    ];
    let seen = bench.run(turns).await;
    let end = RunEnd {
        is_saved: true,
        outcome: DONE,
        answer: "Done.".into(),
        facts: vec![changed("a.rs")],
        used: Usage::default(),
    };
    assert_eq!(seen.end, end);
    let told = ["reply: Let me see.edit", "c1: changed", "reply: Done."];
    assert_eq!(seen.told(), told);
    let names: Vec<_> = seen.events.iter().map(name).collect();
    let expected = [
        "InputBuilt",
        "ModelReplied",
        "ToolDecided",
        "ToolFinished",
        "InputBuilt",
        "ModelReplied",
        "Finished",
    ];
    assert_eq!(names, expected);
}

/// The name of an event, as it is in the code.
fn name(event: &RunEvent) -> String {
    let text = format!("{event:?}");
    let end = text.find(|letter: char| !letter.is_alphabetic());
    text[..end.unwrap_or(text.len())].into()
}

#[tokio::test(start_paused = true)]
async fn reads_run_together_and_the_rest_alone_in_order() {
    let bench = bench();
    let log = bench.log.clone();
    let turns = vec![
        calls(&["read1", "read2", "edit", "read3", "no"]),
        says("Done."),
    ];
    let seen = bench.run(turns).await;
    let log = log.lock().expect("no test panics here");
    let work: Vec<_> = log.iter().filter(|line| line.contains(' ')).collect();
    let expected = [
        "start read1",
        "start read2",
        "end read2",
        "end read1",
        "start edit",
        "end edit",
        "start read3",
        "end read3",
    ];
    assert_eq!(work, expected);
    // In the order asked, although the second was ready first. A refusal is a result too.
    let results = [
        "c1: read1 worked",
        "c2: read2 worked",
        "c3: edit worked",
        "c4: read3 worked",
        "c5: use another tool",
    ];
    assert_eq!(seen.told()[1..6], results);
}

#[tokio::test(start_paused = true)]
async fn the_event_says_when_a_tool_really_worked() {
    let mut bench = bench();
    let clock = bench.clock.clone();
    bench.work = Box::new(move |_, _| {
        clock.forward(Duration::from_secs(5));
        done("worked")
    });
    let seen = bench
        .run(vec![calls(&["edit", "run"]), says("Done.")])
        .await;
    let mut times = Vec::new();
    for event in &seen.events {
        if let RunEvent::ToolFinished { worked, .. } = event {
            let worked = worked.expect("it is always known now");
            times.push((worked.from.timestamp(), worked.to.timestamp()));
        }
    }
    // The second one waited for the first.
    assert_eq!(times, [(0, 5), (5, 10)]);
}

#[tokio::test(start_paused = true)]
async fn what_happened_is_in_the_conversation_before_the_event_says_so() {
    let bench = bench();
    let log = bench.log.clone();
    bench.run(vec![calls(&["edit"]), says("Done.")]).await;
    let log = log.lock().expect("no test panics here");
    let expected = [
        "event",
        "entry",
        "event",
        "event",
        "start edit",
        "end edit",
        "entry",
        "event",
        "event",
        "entry",
        "event",
        "event",
    ];
    assert_eq!(*log, expected);
}

#[tokio::test(start_paused = true)]
async fn a_stopped_run_starts_nothing_more() {
    let mut bench = bench();
    bench.work = Box::new(|call, scope| {
        if call.tool.0 == "edit" {
            scope.cancel.cancel();
        }
        done_with("worked", vec![changed("a.rs")])
    });
    let seen = bench.run(vec![calls(&["edit", "edit2", "edit3"])]).await;
    assert_eq!(seen.end.outcome, RunOutcome::Cancelled);
    let not_started = "Not started, because the user stopped the run.";
    let told = [
        "reply: edit,edit2,edit3".into(),
        "c1: worked".into(),
        format!("c2: {not_started}"),
        format!("c3: {not_started}"),
    ];
    assert_eq!(seen.told(), told);
    assert_eq!(
        seen.events.last(),
        Some(&RunEvent::Finished(RunOutcome::Cancelled))
    );
}

#[tokio::test(start_paused = true)]
async fn a_reply_the_user_stopped_is_kept() {
    let turn = Box::new(|scope: &crate::protocol::RunScope| {
        scope.cancel.cancel();
        Ok(super::support::reply(
            "Half an ans",
            &[],
            StopReason::Stopped,
        ))
    });
    let seen = bench().run(vec![turn]).await;
    assert_eq!(seen.end.outcome, RunOutcome::Cancelled);
    assert_eq!(seen.told(), ["reply: Half an ans"]);
}

#[tokio::test(start_paused = true)]
async fn the_run_ends_when_something_cannot_be_saved() {
    for breaks_at in 0..5 {
        let mut bench = bench();
        bench.events_break_at = Some(breaks_at);
        let turns = vec![calls(&["edit"]), says("Done.")];
        let seen = bench.run(turns).await;
        let why = "what happened could not be saved: the store is not available: the disk is full";
        assert_eq!(seen.end.outcome, failed(why));
        assert!(!seen.end.is_saved);
        assert_eq!(seen.events.len(), breaks_at);
    }
}

async fn with_context_problem(problem: ContextError) -> Seen {
    let mut bench = bench();
    bench.context_problem = Some(problem);
    bench.run(Vec::new()).await
}

#[tokio::test(start_paused = true)]
async fn without_an_input_the_run_ends() {
    let seen = with_context_problem(ContextError::DoesNotFit).await;
    let outcome = failed(&ContextError::DoesNotFit.to_string());
    assert_eq!(seen.events, [RunEvent::Finished(outcome)]);
    let seen = with_context_problem(ContextError::Cancelled).await;
    assert_eq!(seen.end.outcome, RunOutcome::Cancelled);
    let seen = with_context_problem(StoreError::OutOfDate.into()).await;
    assert!(matches!(seen.end.outcome, RunOutcome::Failed(_)));
    assert_eq!(seen.events, [], "what cannot be saved is not saved");
}

#[tokio::test(start_paused = true)]
async fn a_refused_call_does_not_separate_reads() {
    let bench = bench();
    let log = bench.log.clone();
    let turns = vec![calls(&["read1", "no", "read2"]), says("Done.")];
    bench.run(turns).await;
    let log = log.lock().expect("no test panics here");
    let work: Vec<_> = log.iter().filter(|line| line.contains(' ')).collect();
    assert_eq!(
        work,
        ["start read1", "start read2", "end read2", "end read1"]
    );
}

#[tokio::test(start_paused = true)]
async fn the_model_gets_the_effort_of_the_request() {
    let mut bench = bench();
    bench.chosen_model.effort = Some(Effort::High);
    let seen = bench.run(vec![says("Done.")]).await;
    assert_eq!(seen.asked[0].1.effort, Some(Effort::High));
}

#[tokio::test(start_paused = true)]
async fn a_picture_is_in_the_conversation_but_not_in_the_events() {
    let mut bench = bench();
    bench.work = Box::new(|_, _| {
        let picture = Fact::PictureTaken(picture(10, 10));
        done_with("taken", vec![changed("a.rs"), picture])
    });
    let turns = vec![ends_with("", &["look"], StopReason::ToolCalls), says("Ok.")];
    let seen = bench.run(turns).await;
    let facts = seen.events.iter().find_map(|event| {
        if let RunEvent::ToolFinished { facts, .. } = event {
            Some(facts.clone())
        } else {
            None
        }
    });
    assert_eq!(facts, Some(vec![changed("a.rs")]));
    assert_eq!(seen.end.facts.len(), 2);
}
