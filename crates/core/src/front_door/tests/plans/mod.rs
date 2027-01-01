//! Runs that build a plan. The reviewer is a real sub-agent, and its model follows the same script.

use std::sync::Mutex;

use serde_json::{json, Value};

mod going_back;
mod long;

use super::support::{bench as plain_bench, bench_with, request, Bench, Turn, User, CHAT};
use crate::{
    front_door::StartError,
    protocol::{
        AnsweredBy, Approval, ApprovalAnswer, AskedBy, CheckName, CompactionMethod, DoneStep,
        Entry, OpenWorkflow, Reason, RunEvent, RunOutcome, StepEnd, WorkflowChoice, WorkflowName,
    },
    recipe::RecipeBuilder,
    test_support::put,
};

const PLAN: &str = "\
# Three words
The file grows. **Decisions**
- Only small letters.

## Two
It says two.
- done when: `grep two a.txt`

## Three
It says three.
- done when: `grep three a.txt`

## Four
It says four.
- done when: `grep four a.txt`
";

const DONE: &str = "It is there, and a.txt is the place.\nVERDICT: done";
const NOT_DONE: &str = "The word is only pretended.\nVERDICT: not done";

fn with_plan(bench: Bench) -> Bench {
    put(bench.folder.path(), ".rusty/plans/words.md", PLAN);
    bench
}

fn bench(turns: Vec<Turn>) -> Bench {
    with_plan(plain_bench(turns))
}

fn start(name: &str) -> RecipeBuilder {
    let name = WorkflowName(name.into());
    request("build the plan").workflow(WorkflowChoice::Start(name))
}

fn write(before: &str, text: &str) -> Turn {
    let change =
        json!({ "kind": "replace", "path": "a.txt", "old_text": before, "new_text": text });
    Turn::Call("apply_changes", json!({ "changes": [change] }))
}

fn call(step: usize, action: &str) -> Value {
    let text = format!("Report number {step}.");
    json!({ "step": step, "action": action, "text": text })
}

fn done(step: usize) -> Turn {
    Turn::Call("workflow_step", call(step, "done"))
}

fn waits(step: usize) -> Turn {
    Turn::Call("workflow_step", call(step, "wait"))
}

async fn plan(bench: &Bench) -> OpenWorkflow {
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    chat.notes.workflow.expect("there is one")
}

/// What the model read, for each time it was asked.
fn told(bench: &Bench) -> Vec<String> {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let told = inputs.iter().map(|input| format!("{:?}", input.history));
    told.collect()
}

fn completed(not_passed: &[&str]) -> RunEvent {
    let names = not_passed.iter().map(|name| CheckName((*name).into()));
    let not_passed = names.collect();
    RunEvent::Finished(RunOutcome::Completed { not_passed })
}

/// All three milestones. The first is sent back once.
fn whole_plan() -> Vec<Turn> {
    vec![
        write("one", "one two"),
        done(1),
        Turn::Say(NOT_DONE),
        done(1),
        Turn::Say(DONE),
        write("two", "two three"),
        done(2),
        Turn::Say(DONE),
        write("three", "three four"),
        done(3),
        Turn::Say(DONE),
        Turn::Say("built"),
    ]
}

#[tokio::test]
async fn each_milestone_is_reviewed() {
    let bench = bench(whole_plan());
    let events = bench.run(start("plans/words")).await;
    assert_eq!(events.last(), Some(&completed(&[])));
    let told = told(&bench);
    for part in [
        "Only small letters.",
        "It says two.",
        "`grep two a.txt`",
        "- a.txt",
        "Report number 1.",
    ] {
        assert!(told[2].contains(part), "{part}: {}", told[2]);
    }
    assert!(
        !told[2].contains("It says three."),
        "the reviewer: {}",
        told[2]
    );
    assert!(
        told[3].contains("The word is only pretended."),
        "{}",
        told[3]
    );
}

#[tokio::test]
async fn the_next_milestone_knows_the_plan_and_the_reports_and_nothing_else() {
    let bench = bench(whole_plan());
    let events = bench.run(start("plans/words")).await;
    let told = told(&bench);
    let fresh = &told[5];
    for part in [
        "build the plan",
        "Only small letters.",
        "It says three.",
        "Report number 1.",
        "a.txt is the place",
        "a.txt (changed)",
    ] {
        assert!(fresh.contains(part), "{part}: {fresh}");
    }
    for gone in ["one two", "only pretended", "It says four."] {
        assert!(!fresh.contains(gone), "{gone}: {fresh}");
    }
    let fresh_starts = events.iter().filter(|event| {
        matches!(event, RunEvent::Compacted(report) if report.method == CompactionMethod::NewMilestone)
    });
    assert_eq!(fresh_starts.count(), 2, "none after the last one");
    assert!(told[11].contains("three four"), "the last one stays");

    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let by_user = inputs
        .iter()
        .filter(|input| input.asked_by == AskedBy::User);
    assert_eq!(
        by_user.count(),
        1,
        "a fresh start is no message of the user"
    );
}

#[tokio::test]
async fn the_user_decides_when_the_review_comes_to_no_end() {
    let answer = |approval| ApprovalAnswer {
        approval,
        by: AnsweredBy::User,
    };
    // Three commands come before the first question.
    let mut answers: Vec<_> = (0..3).map(|_| answer(Approval::Once)).collect();
    answers.push(answer(Approval::Refused(None)));
    let user = User {
        answers: Mutex::new(answers.into()),
        ..User::default()
    };
    let mut turns = vec![write("one", "one two")];
    for _ in 0..4 {
        turns.extend([done(1), Turn::Say(NOT_DONE)]);
    }
    turns.extend([waits(2), Turn::Say("May I?")]);
    let bench = with_plan(bench_with(user, turns));
    bench.run(start("plans/words")).await;
    let told = told(&bench);
    assert!(told[7].contains("The user did not agree"), "{}", told[7]);
    let done = plan(&bench).await.done;
    assert_eq!(done.len(), 1, "the user agreed the second time");
    assert_eq!(done[0].end, StepEnd::Proven);
    assert_eq!(
        done[0].review.as_deref(),
        Some("The word is only pretended.")
    );
}

#[tokio::test]
async fn messages_of_the_user_stay_when_a_milestone_begins() {
    let bench = bench(vec![
        waits(1),
        Turn::Say("Which word?"),
        write("one", "one two"),
        done(1),
        Turn::Say(DONE),
        write("two", "two three"),
        done(2),
        Turn::Say(DONE),
        waits(3),
        Turn::Say("ok"),
    ]);
    bench.run(start("plans/words")).await;
    bench.run(request("only even numbers")).await;
    let told = told(&bench);
    assert!(told[8].contains("only even numbers"), "{}", told[8]);
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let messages = chat
        .entries
        .iter()
        .filter(|saved| matches!(saved.entry, Entry::User(_)));
    assert_eq!(messages.count(), 2, "the user still sees everything");
}

#[tokio::test]
async fn the_app_can_write_the_plan_itself() {
    let text = "# Two\n## Change\n- done when: `grep two a.txt`\n";
    let written = |text: &str| {
        let name = WorkflowName("plans/0001-albums".into());
        let text = text.into();
        request("build it").workflow(WorkflowChoice::StartText { name, text })
    };
    let bench = bench(vec![waits(1), Turn::Say("ok")]);
    bench.run(written(text)).await;
    assert_eq!(plan(&bench).await.workflow.title, "Two");
    let refused = bench.core.start(written("# Two\n").build()).await;
    let Err(StartError::Rejected(rejection)) = refused else {
        panic!("it has no milestones");
    };
    let why = "This cannot be started. it has no steps, such as \"## Build\"";
    assert_eq!(rejection.reasons, [Reason::new(why)]);
}

#[tokio::test]
async fn a_plan_that_cannot_be_used_is_refused() {
    let bench = bench(Vec::new());
    put(bench.folder.path(), ".rusty/plans/broken.md", "# Broken\n");
    for (name, why) in [
        ("plans/broken", "it has no steps"),
        ("plans/none", "does not exist"),
    ] {
        let Err(StartError::Rejected(refused)) = bench.core.start(start(name).build()).await else {
            panic!("it is refused");
        };
        assert!(refused.reasons[0].0.contains(why), "{refused:?}");
    }
}
