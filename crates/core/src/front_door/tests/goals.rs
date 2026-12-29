//! Whole runs on a goal. The reviewer is a real sub-agent, and its model follows the same script.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use tokio::sync::Notify;

use super::support::{bench, change, message, request, rest, until, Bench, Turn, CHAT};
use crate::{
    front_door::StartError,
    protocol::{
        CheckName, GoalChoice, GoalVerdict, Mode, OpenGoal, RunEvent, RunOutcome, WorkflowChoice,
        WorkflowName,
    },
    recipe::RecipeBuilder,
    test_support::put,
    tools::Decisions,
};

const DONE: &str = "It is there.\nVERDICT: done";
const NEARER: &str = "The tests are missing.\nVERDICT: nearer";
const BLOCKED: &str = "The password is missing.\nVERDICT: blocked";

fn set_goal() -> RecipeBuilder {
    request("make a.txt say two").goal(GoalChoice::Set)
}

async fn goal(bench: &Bench) -> Option<OpenGoal> {
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    chat.notes.goal
}

fn verdicts(goal: &OpenGoal) -> Vec<GoalVerdict> {
    goal.reviews.iter().map(|review| review.verdict).collect()
}

fn told(bench: &Bench, number: usize) -> String {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    format!("{:?}", inputs[number].history)
}

fn completed(not_passed: &[&str]) -> RunEvent {
    let names = not_passed.iter().map(|name| CheckName((*name).into()));
    let not_passed = names.collect();
    RunEvent::Finished(RunOutcome::Completed { not_passed })
}

#[tokio::test]
async fn the_reviewer_reads_the_files_and_sends_the_agent_back() {
    let bench = bench(vec![
        change(),
        Turn::Say("done"),
        Turn::Call("read_file", json!({ "path": "a.txt" })),
        Turn::Say(NEARER),
        Turn::Say("really done"),
        Turn::Say(DONE),
        Turn::Say("you are welcome"),
    ]);
    let events = bench.run(set_goal()).await;
    assert_eq!(events.last(), Some(&completed(&[])));
    let open = goal(&bench).await.expect("there is one");
    assert_eq!(open.said, ["make a.txt say two"]);
    assert_eq!(verdicts(&open), [GoalVerdict::Nearer, GoalVerdict::Done]);

    assert!(told(&bench, 0).contains("The next message of the user is a goal."));
    let (task, read) = (told(&bench, 2), told(&bench, 3));
    assert!(
        task.contains("- a.txt") && !task.contains("Changes the text"),
        "{task}"
    );
    assert!(read.contains("two"), "it sees the change: {read}");
    let sent_back = told(&bench, 4);
    assert!(
        sent_back.contains("It is not reached yet:\\nThe tests are missing."),
        "{sent_back}"
    );

    // A goal that is reached is over.
    let events = bench.run(request("thanks")).await;
    assert!(matches!(&events[0], RunEvent::LetIn(pass) if pass.goal.is_none()));
    assert_eq!(goal(&bench).await, Some(open));
}

#[tokio::test]
async fn the_next_message_goes_on_with_an_open_goal() {
    let bench = bench(vec![
        Turn::Say("I need the password"),
        Turn::Say(BLOCKED),
        change(),
        Turn::Say("done"),
        Turn::Say(DONE),
    ]);
    let events = bench.run(set_goal()).await;
    assert_eq!(events.last(), Some(&completed(&["goal_reached"])));
    bench.run(request("it is 1234")).await;
    let open = goal(&bench).await.expect("there is one");
    assert_eq!(open.said, ["make a.txt say two", "it is 1234"]);
    assert_eq!(verdicts(&open), [GoalVerdict::Blocked, GoalVerdict::Done]);
    let task = told(&bench, 4);
    assert!(
        task.contains("it is 1234") && task.contains("The password is missing."),
        "{task}"
    );
}

#[tokio::test]
async fn it_rests_in_plan_mode_and_ends_when_the_user_gives_it_up() {
    let bench = bench(vec![
        Turn::Say("Which file?"),
        Turn::Say(BLOCKED),
        Turn::Say("a plan"),
        Turn::Say("ok"),
    ]);
    bench.run(set_goal()).await;
    let planned = bench.run(request("plan it").mode(Mode::Plan)).await;
    assert_eq!(planned.last(), Some(&completed(&[])));
    assert!(goal(&bench).await.is_some_and(|goal| goal.is_open()));
    bench.run(request("stop").goal(GoalChoice::Leave)).await;
    assert_eq!(goal(&bench).await, None);
    assert!(told(&bench, 3).contains("The user gave up the goal."));
}

#[tokio::test]
async fn one_that_cannot_be_worked_on_is_refused() {
    let bench = bench(vec![Turn::Say("Which file?"), Turn::Say(BLOCKED)]);
    let release = "# Release\n## Tag\nTag it.\n";
    put(bench.folder.path(), ".rusty/workflows/release.md", release);
    let refused = |recipe: RecipeBuilder| async {
        let Err(StartError::Rejected(rejection)) = bench.core.start(recipe.build()).await else {
            panic!("it is let in");
        };
        rejection.reasons[0].0.clone()
    };
    let why = refused(set_goal().mode(Mode::Plan)).await;
    assert_eq!(why, "A goal needs execute or virtual mode, with all tools.");
    bench.run(set_goal()).await;
    let start = WorkflowChoice::Start(WorkflowName("release".into()));
    let why = refused(request("release it").workflow(start)).await;
    assert!(
        why.starts_with("A chat works on a goal or on a workflow"),
        "{why}"
    );
}

#[tokio::test]
async fn undoing_the_run_takes_back_its_goal() {
    let bench = bench(vec![change(), Turn::Say("done"), Turn::Say(DONE)]);
    bench.run(set_goal()).await;
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the file");
    assert_eq!(goal(&bench).await, None);
}

/// A run whose reviewer waits until the test goes on.
async fn in_review(more: Vec<Turn>) -> (Bench, crate::front_door::RunHandle, Arc<Notify>) {
    let go_on = Arc::new(Notify::new());
    let mut turns = vec![Turn::Say("done"), Turn::WaitFor(go_on.clone(), DONE)];
    turns.extend(more);
    let bench = bench(turns);
    let handle = bench.core.start(set_goal().build()).await;
    let handle = handle.expect("it is let in");
    while bench.script.inputs.lock().expect("no crash holds it").len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    (bench, handle, go_on)
}

#[tokio::test]
async fn stop_ends_the_review_too_and_leaves_the_goal_open() {
    let (bench, mut handle, _) = in_review(Vec::new()).await;
    handle.cancel();
    let events = rest(&mut handle).await;
    assert_eq!(
        events.last(),
        Some(&RunEvent::Finished(RunOutcome::Cancelled))
    );
    let reviewed = |event: &RunEvent| matches!(event, RunEvent::FinishChecked(_));
    assert!(!events.iter().any(reviewed));
    let open = goal(&bench).await.expect("there is one");
    assert!(open.is_open() && open.reviews.is_empty());
}

#[tokio::test]
async fn a_message_during_the_review_is_still_answered() {
    let (bench, mut handle, go_on) = in_review(vec![Turn::Say("yes")]).await;
    handle.send(message("is it good?")).await.expect("it works");
    go_on.notify_one();
    let read = |event: &RunEvent| matches!(event, RunEvent::MessageRead(_));
    until(&mut handle, read).await;
    assert_eq!(rest(&mut handle).await.last(), Some(&completed(&[])));
    assert_eq!(
        verdicts(&goal(&bench).await.expect("there is one")),
        [GoalVerdict::Done]
    );
}
