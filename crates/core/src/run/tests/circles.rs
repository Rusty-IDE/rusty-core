//! An agent that goes in circles.

use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

use serde_json::json;

use super::support::{bench, calls, done, done_with, from_user, says, Bench, Seen, Turn};
use crate::{
    protocol::{
        CheckCovers, CheckRanResult, Fact, LiveEvent, Reason, ReplyPart, RunOutcome, ToolArguments,
        ToolOutcome, ToolProblem,
    },
    test_support::{path, watched_run_scope},
};

/// `count` replies that each ask for this one tool, always with the same arguments, and then an answer.
fn times(count: usize, tool: &'static str) -> Vec<Turn> {
    let mut turns: Vec<_> = (0..count).map(|_| calls(&[tool])).collect();
    turns.push(says("Done."));
    turns
}

/// The same, with other arguments each time.
fn each_different(count: usize) -> Vec<Turn> {
    let turns = times(count, "run").into_iter().enumerate();
    turns.map(|(number, turn)| with(number, turn)).collect()
}

/// This turn, with the same arguments for each of its calls.
fn with(arguments: usize, turn: Turn) -> Turn {
    Box::new(move |scope| {
        let mut reply = turn(scope)?;
        for part in &mut reply.parts {
            if let ReplyPart::ToolCall(call) = part {
                call.arguments = ToolArguments::Json(json!(arguments));
            }
        }
        Ok(reply)
    })
}

fn failed(facts: Vec<Fact>) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::WorkFailed,
        text: "no such file".into(),
        facts,
    }
}

/// A bench whose tools answer with what this gives for the first call, the second and so on.
fn answering(answer: impl Fn(u32) -> ToolOutcome + Send + Sync + 'static) -> Bench {
    let mut bench = bench();
    let count = AtomicU32::new(0);
    bench.work = Box::new(move |_, _| answer(1 + count.fetch_add(1, SeqCst)));
    bench
}

/// After which entries the agent got advice, counted from the request.
fn advised(seen: &Seen) -> Vec<usize> {
    let told = seen.told();
    let is_advice = |line: &String| line.starts_with("advice in_circles");
    let places = told.iter().enumerate();
    places
        .filter(|(_, line)| is_advice(line))
        .map(|(place, _)| place)
        .collect()
}

fn completed() -> RunOutcome {
    RunOutcome::Completed { not_passed: vec![] }
}

#[tokio::test(start_paused = true)]
async fn the_same_result_again_and_again_brings_advice_and_then_ends_the_run() {
    // Each call is a reply and a result, so the advice comes after the third.
    let seen = bench().run(times(5, "look")).await;
    assert_eq!(advised(&seen), [6]);
    assert_eq!(seen.end.outcome, completed());

    let seen = bench().run(times(9, "look")).await;
    let why = "the agent called look 6 times in a row with the same result";
    assert_eq!(seen.end.outcome, RunOutcome::Stopped(Reason::new(why)));
    assert_eq!(advised(&seen), [6]);
}

#[tokio::test(start_paused = true)]
async fn the_number_of_an_output_and_the_time_it_took_make_no_difference() {
    let bench = answering(|time| {
        done(&format!(
            "error in 0.{time}2s\n[shortened from 90{time} to 80{time} characters; read_output {time} has all of it]"
        ))
    });
    let seen = bench.run(times(9, "run")).await;
    assert!(matches!(seen.end.outcome, RunOutcome::Stopped(_)));
}

#[tokio::test(start_paused = true)]
async fn another_result_or_another_call_is_no_circle() {
    // Such as a debugger that goes on to the next stop.
    let seen = answering(|time| done(&format!("i = {time}")));
    let seen = seen.run(times(9, "go on")).await;
    assert_eq!((advised(&seen), seen.end.outcome), (vec![], completed()));

    // A check is run again after each change.
    let turns = (0..6).flat_map(|_| [calls(&["check"]), calls(&["edit"])]);
    let seen = bench().run(turns.chain([says("Done.")]).collect()).await;
    assert_eq!((advised(&seen), seen.end.outcome), (vec![], completed()));

    let seen = bench().run(each_different(9)).await;
    assert_eq!((advised(&seen), seen.end.outcome), (vec![], completed()));
}

#[tokio::test(start_paused = true)]
async fn many_same_calls_in_one_reply_get_advice_first() {
    let turns = [calls(&["look"; 12]), calls(&["look"]), says("Done.")];
    let turns = turns.into_iter().map(|turn| with(1, turn));
    let seen = bench().run(turns.collect()).await;
    // After the reply and all its results, never between them. One more call is not the end either.
    assert_eq!(advised(&seen), [13]);
    assert_eq!(seen.end.outcome, completed());
}

#[tokio::test(start_paused = true)]
async fn four_failed_calls_in_a_row_bring_advice_but_never_end_the_run() {
    let mut bench = answering(|_| failed(vec![]));
    let (scope, mut shown) = watched_run_scope();
    bench.scope.live = scope.live;
    let seen = bench.run(each_different(9)).await;
    // After the fourth and the eighth.
    assert_eq!(advised(&seen), [8, 17]);
    assert_eq!(seen.end.outcome, completed());
    let mut warned = 0;
    while let Ok(event) = shown.try_recv() {
        warned += u32::from(matches!(event, LiveEvent::Warning(_)));
    }
    assert_eq!(warned, 2);
}

#[tokio::test(start_paused = true)]
async fn a_success_or_a_red_check_is_no_failed_call() {
    let seen = answering(|time| {
        if time == 4 {
            done("ok")
        } else {
            failed(vec![])
        }
    });
    assert_eq!(advised(&seen.run(each_different(7)).await), [0; 0]);

    let red = || Fact::CheckRan {
        name: "test".into(),
        project: path("app"),
        result: CheckRanResult::Failed,
        covers: CheckCovers::Everything,
    };
    let seen = answering(move |_| failed(vec![red()]));
    assert_eq!(advised(&seen.run(each_different(9)).await), [0; 0]);
}

#[tokio::test(start_paused = true)]
async fn a_message_that_waits_is_read_before_the_run_is_stopped() {
    let mut bench = bench();
    let app = bench.app.clone();
    let count = AtomicU32::new(0);
    bench.work = Box::new(move |_, _| {
        if count.fetch_add(1, SeqCst) == 5 {
            app.try_send(from_user(1, "look elsewhere"))
                .expect("there is room");
        }
        done_with("the same", vec![])
    });
    let seen = bench.run(times(6, "look")).await;
    assert_eq!(seen.end.outcome, completed());
    assert!(seen.told().contains(&"user: look elsewhere".to_owned()));
}
