//! Whole runs in which the agent asks the user something.

use std::{sync::Mutex, time::Duration};

use serde_json::json;

use super::support::{bench_with, request, rest, Bench, Turn, User};
use crate::protocol::{Answer, AnsweredBy, GoalChoice, Limits, Mode, RunEvent, RunOutcome};

const DONE: &str = "It is there.\nVERDICT: done";

fn ask() -> Turn {
    let red = json!({ "answer": "Red", "why": "It is used already." });
    let blue = json!({ "answer": "Blue", "why": "It is calm." });
    let asked = json!({ "question": "Which colour?", "recommended": red, "others": [blue] });
    Turn::Call("ask_user", asked)
}

fn who_says(text: &str) -> User {
    let by = AnsweredBy::User;
    let text = text.into();
    User {
        says: Mutex::new([Answer { text, by }].into()),
        ..User::default()
    }
}

fn read(bench: &Bench, number: usize) -> String {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    format!("{:?}", inputs[number].history)
}

/// Whether the model had the tool in this turn.
fn has_tool(bench: &Bench, number: usize) -> bool {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let mut tools = inputs[number].tools.iter();
    tools.any(|tool| tool.name.0 == "ask_user")
}

fn asked(bench: &Bench) -> usize {
    let questions = bench.user.questions.lock().expect("no crash holds it");
    questions.len()
}

fn is_completed(events: &[RunEvent]) -> bool {
    let end = events.last();
    matches!(end, Some(RunEvent::Finished(RunOutcome::Completed { .. })))
}

#[tokio::test]
async fn the_run_goes_on_with_the_answer_and_thinking_takes_no_time() {
    let user = User {
        thinks: Duration::from_millis(1500),
        ..who_says("Green")
    };
    let bench = bench_with(user, vec![ask(), Turn::Say("green it is")]);
    let limits = Limits {
        time: Some(Duration::from_millis(1400)),
        ..Limits::default()
    };
    let events = bench.run(request("paint it").limits(limits)).await;
    assert!(is_completed(&events), "{events:?}");
    assert_eq!(asked(&bench), 1);
    let read = read(&bench, 1);
    assert!(read.contains("The user answered: Green"), "{read}");
}

#[tokio::test]
async fn it_can_ask_in_plan_mode_but_not_when_nobody_is_there() {
    let bench = bench_with(who_says("Red"), vec![ask(), Turn::Say("a plan")]);
    bench.run(request("plan it").mode(Mode::Plan)).await;
    assert_eq!(asked(&bench), 1);

    let away = User {
        is_away: true,
        ..User::default()
    };
    let bench = bench_with(away, vec![Turn::Say("done")]);
    bench.run(request("paint it")).await;
    assert!(!has_tool(&bench, 0));
}

#[tokio::test]
async fn a_helper_cannot_ask() {
    let helper = Turn::Call("start_agent", json!({ "task": "look" }));
    let turns = vec![helper, Turn::Say("found"), Turn::Say("done")];
    let bench = bench_with(User::default(), turns);
    bench.run(request("look")).await;
    assert!(has_tool(&bench, 0) && !has_tool(&bench, 1));
}

#[tokio::test]
async fn the_reviewer_of_a_goal_knows_what_the_user_decided() {
    let turns = vec![ask(), Turn::Say("done"), Turn::Say(DONE), Turn::Say("bye")];
    let bench = bench_with(who_says("Leave it as it is"), turns);
    let events = bench.run(request("paint it").goal(GoalChoice::Set)).await;
    assert!(is_completed(&events), "{events:?}");
    let task = read(&bench, 2);
    assert!(task.contains("Leave it as it is"), "{task}");
    assert!(task.contains("(This answers: Which colour?)"), "{task}");
}

#[tokio::test]
async fn stop_ends_the_run_while_a_question_is_open() {
    let bench = bench_with(User::default(), vec![ask()]);
    let run = bench.core.start(request("paint it").build()).await;
    let mut run = run.expect("it is let in");
    while asked(&bench) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    run.cancel();
    let events = rest(&mut run).await;
    let end = events.last();
    assert_eq!(end, Some(&RunEvent::Finished(RunOutcome::Cancelled)));
}
