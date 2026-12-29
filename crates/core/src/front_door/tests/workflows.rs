//! Runs that work on a workflow.

use std::{sync::Mutex, time::Duration};

use serde_json::{json, Value};

use super::support::{
    bench as plain_bench, bench_with, change, request, until, Bench, Turn, User, CHAT,
};
use crate::{
    front_door::StartError,
    protocol::{
        Action, AnsweredBy, Approval, ApprovalAnswer, CheckName, Entry, Mode, OpenWorkflow, Reason,
        RunEvent, RunOutcome, StepEnd, ToolOutcome, WorkflowChoice, WorkflowName,
    },
    recipe::RecipeBuilder,
    test_support::put,
    tools::Decisions,
};

/// The first step is done when `a.txt` says "two", and the last one when the value is right.
const RELEASE: &str = "\
# Release
Ask me if something looks unfinished.

## Change
Change the file.
- done when: `grep two a.txt`

## Tag
Choose the tag.
- ask me

## Publish
Publish {tag}.
- done when: `test {tag} = v2`
";

fn with_release(bench: Bench) -> Bench {
    put(bench.folder.path(), ".rusty/workflows/release.md", RELEASE);
    bench
}

fn bench(turns: Vec<Turn>) -> Bench {
    with_release(plain_bench(turns))
}

/// The user gives these answers first.
fn bench_answering(answers: Vec<ApprovalAnswer>, turns: Vec<Turn>) -> Bench {
    let user = User {
        answers: Mutex::new(answers.into()),
        ..User::default()
    };
    with_release(bench_with(user, turns))
}

fn start(name: &str) -> RecipeBuilder {
    let name = WorkflowName(name.into());
    request("release it").workflow(WorkflowChoice::Start(name))
}

fn report(step: usize, action: &str, values: Value) -> Turn {
    Turn::Call(
        "workflow_step",
        json!({ "step": step, "action": action, "text": "I did it.", "values": values }),
    )
}

fn done(step: usize) -> Turn {
    report(step, "done", json!({}))
}

async fn open_workflow(bench: &Bench) -> Option<OpenWorkflow> {
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    chat.notes.workflow
}

/// How every step ended until now.
async fn ends(bench: &Bench) -> Vec<StepEnd> {
    let open = open_workflow(bench).await.expect("there is one");
    open.done.iter().map(|step| step.end).collect()
}

/// What the step tool answered, one text for each call.
async fn answers(bench: &Bench) -> Vec<String> {
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let answers = chat.entries.into_iter().filter_map(|saved| {
        let Entry::ToolResult { outcome, .. } = saved.entry else {
            return None;
        };
        match outcome {
            ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => Some(text),
            ToolOutcome::Stopped { .. } => None,
        }
    });
    answers.collect()
}

fn had_step_tool(bench: &Bench) -> Vec<bool> {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let has = |tool: &str| tool == "workflow_step";
    let had = inputs
        .iter()
        .map(|input| input.tools.iter().any(|tool| has(&tool.name.0)));
    had.collect()
}

fn outcome(events: &[RunEvent]) -> &RunOutcome {
    let Some(RunEvent::Finished(outcome)) = events.last() else {
        panic!("{events:?}");
    };
    outcome
}

fn not_finished() -> RunOutcome {
    RunOutcome::Completed {
        not_passed: vec![CheckName("workflow_finished".into())],
    }
}

#[tokio::test]
async fn a_step_ends_only_when_its_command_passes() {
    let bench = bench(vec![
        done(1),
        change(),
        done(1),
        done(2),
        report(3, "done", json!({ "tag": "v2" })),
        Turn::Say("released"),
        Turn::Say("bye"),
    ]);
    let events = bench.run(start("release")).await;
    let not_passed = Vec::new();
    assert_eq!(*outcome(&events), RunOutcome::Completed { not_passed });
    use StepEnd::{Agreed, Proven};
    assert_eq!(ends(&bench).await, [Proven, Agreed, Proven]);

    let answers = answers(&bench).await;
    assert!(
        answers[0].contains("`grep two a.txt` did not pass:\nexit code 1"),
        "{}",
        answers[0]
    );
    assert!(answers[2].starts_with("Step 2 of 3: Tag"), "{}", answers[2]);
    assert!(answers[4].starts_with("Every step is behind you"));

    // What came before stays the same, or the provider's cache would be lost.
    let inputs = bench
        .script
        .inputs
        .lock()
        .expect("no crash holds it")
        .clone();
    for (one, next) in inputs.iter().zip(&inputs[1..]) {
        assert_eq!(one.history[..], next.history[..one.history.len()]);
    }
    let first = format!("{:?}", inputs[0].history);
    assert!(first.contains("Change the file.") && !first.contains("Choose the tag."));

    // A finished one is over.
    bench.run(request("thanks")).await;
    assert_eq!(had_step_tool(&bench)[5..], [true, false]);
}

fn auto_mode() -> ApprovalAnswer {
    ApprovalAnswer {
        approval: Approval::Once,
        by: AnsweredBy::AutoMode,
    }
}

fn refuses(why: &str) -> ApprovalAnswer {
    ApprovalAnswer {
        approval: Approval::Refused(Some(Reason::new(why))),
        by: AnsweredBy::User,
    }
}

#[tokio::test]
async fn auto_mode_allows_the_commands_and_the_user_agrees_to_the_step() {
    let turns = vec![
        change(),
        done(1),
        done(2),
        report(2, "done", json!({ "tag": "v2" })),
        report(2, "done", json!({ "tag": "v3" })),
        report(3, "wait", json!({})),
        Turn::Say("Shall I publish v3?"),
    ];
    let bench = bench_answering(vec![auto_mode(), auto_mode(), refuses("take v3")], turns);
    bench.run(start("release")).await;
    assert_eq!(ends(&bench).await, [StepEnd::Proven, StepEnd::Agreed]);
    let open = open_workflow(&bench).await.expect("it is open");
    assert_eq!(open.values()["tag"], "v3");
    let answers = answers(&bench).await;
    for (place, part) in [(2, "only the user can agree"), (3, "The reason: take v3.")] {
        assert!(answers[place].contains(part), "{}", answers[place]);
    }

    let asked = bench.user.asked.lock().expect("no crash holds it");
    let expected = Action::EndStep {
        workflow: "Release".into(),
        step: "Tag".into(),
        end: StepEnd::NotProven,
        report: "I did it.\ntag: v3".into(),
    };
    assert_eq!(asked[3].action, expected);
}

#[tokio::test]
async fn the_next_message_goes_on_at_the_same_step_of_the_same_text() {
    let bench = bench(vec![
        change(),
        done(1),
        report(2, "wait", json!({})),
        Turn::Say("Which tag?"),
        done(1),
        done(2),
        report(3, "done", json!({ "tag": "v2" })),
        Turn::Say("released"),
    ]);
    let events = bench.run(start("release")).await;
    let not_passed = Vec::new();
    assert_eq!(*outcome(&events), RunOutcome::Completed { not_passed });
    // An easier file counts only when the workflow is started again.
    let easier = "# Release\n## Nothing\n";
    put(bench.folder.path(), ".rusty/workflows/release.md", easier);
    bench.run(request("v2")).await;
    use StepEnd::{Agreed, Proven};
    assert_eq!(ends(&bench).await, [Proven, Agreed, Proven]);
    let answers = answers(&bench).await;
    assert_eq!(
        answers[3],
        "Nothing changed. The current step is 2, \"Tag\"."
    );
}

#[tokio::test]
async fn a_run_does_not_end_in_the_middle_without_a_word() {
    let bench = bench(vec![
        Turn::Say("done"),
        Turn::Say("done"),
        Turn::Say("done"),
        Turn::Say("done"),
    ]);
    let events = bench.run(start("release")).await;
    assert_eq!(*outcome(&events), not_finished());
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let told = format!("{:?}", inputs[1].history);
    assert!(told.contains("The step \\\"Change\\\" of the workflow is still open"));
}

#[tokio::test]
async fn a_step_is_left_out_only_when_the_user_agrees() {
    let refuses = ApprovalAnswer {
        approval: Approval::Refused(None),
        by: AnsweredBy::User,
    };
    let bench = bench_answering(
        vec![refuses],
        vec![
            report(1, "skip", json!({})),
            report(1, "skip", json!({})),
            report(2, "wait", json!({})),
            Turn::Say("Which tag?"),
        ],
    );
    bench.run(start("release")).await;
    assert_eq!(ends(&bench).await, [StepEnd::Skipped]);
    assert!(answers(&bench).await[0].contains("did not agree"));
    let asked = bench.user.asked.lock().expect("no crash holds it");
    let skips =
        |action: &Action| matches!(action, Action::EndStep { end, .. } if *end == StepEnd::Skipped);
    assert!(asked.len() == 2 && asked.iter().all(|request| skips(&request.action)));
}

#[tokio::test]
async fn wrong_values_change_nothing() {
    let bench = bench(vec![
        change(),
        done(1),
        report(2, "done", json!({ "tag": "--help" })),
        report(2, "done", json!({ "tag": "v1" })),
        report(3, "done", json!({ "tag": "v2" })),
        done(3),
        report(3, "wait", json!({})),
        Turn::Say("The tag is wrong. What now?"),
    ]);
    bench.run(start("release")).await;
    let answers = answers(&bench).await;
    for (place, part) in [
        (2, "take it for an option"),
        (3, "Step 3 of 3: Publish\n\nPublish v1."),
        (4, "\"tag\" is \"v1\" since an earlier step"),
        (5, "`test v1 = v2` did not pass"),
    ] {
        assert!(answers[place].contains(part), "{part}: {}", answers[place]);
    }
    assert_eq!(ends(&bench).await.len(), 2);
}

#[tokio::test]
async fn a_value_that_is_missing_is_asked_for() {
    let bench = bench(vec![
        change(),
        done(1),
        done(2),
        done(3),
        report(3, "wait", json!({})),
        Turn::Say("Which tag?"),
    ]);
    bench.run(start("release")).await;
    let answers = answers(&bench).await;
    assert!(
        answers[3].contains("need these values: tag."),
        "{}",
        answers[3]
    );
}

#[tokio::test]
async fn an_open_workflow_rests_in_plan_mode_and_ends_when_the_user_gives_it_up() {
    let bench = bench(vec![
        report(1, "wait", json!({})),
        Turn::Say("May I?"),
        Turn::Say("It would change a.txt."),
        Turn::Say("ok"),
        Turn::Say("ok"),
    ]);
    bench.run(start("release")).await;
    let planning = request("what would you do?").mode(Mode::Plan);
    let not_passed = Vec::new();
    assert_eq!(
        *outcome(&bench.run(planning).await),
        RunOutcome::Completed { not_passed }
    );
    assert!(open_workflow(&bench).await.is_some());

    let leaves = request("forget it").workflow(WorkflowChoice::Leave);
    bench.run(leaves).await;
    assert_eq!(open_workflow(&bench).await, None);
    bench.run(request("something else")).await;
    assert_eq!(had_step_tool(&bench), [true, true, false, false, false]);
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let told = format!("{:?}", inputs[3].history);
    assert!(told.contains("The user gave up the workflow"), "{told}");
}

#[tokio::test]
async fn one_that_cannot_work_is_not_started() {
    let bench = bench(Vec::new());
    put(bench.folder.path(), ".rusty/workflows/broken.md", "# B\n");
    for (request, why) in [
        (start("cook"), "The workflow \"cook\" does not exist."),
        (
            start("broken"),
            "The workflow cannot be used. .rusty/workflows/broken.md: it has no steps, such as \"## Build\"",
        ),
        (
            start("release").mode(Mode::Plan),
            "A workflow can only be started in execute mode, with all tools.",
        ),
    ] {
        let Err(StartError::Rejected(rejection)) = bench.core.start(request.build()).await else {
            panic!("it is refused: {why}");
        };
        assert_eq!(rejection.reasons, [Reason::new(why)]);
    }
    let found = bench.core.workflows().await;
    assert_eq!((found.workflows.len(), found.problems.len()), (1, 1));
}

#[tokio::test]
async fn undoing_a_run_takes_back_its_steps() {
    let bench = bench(vec![
        report(1, "wait", json!({})),
        Turn::Say("May I?"),
        change(),
        done(1),
        report(2, "wait", json!({})),
        Turn::Say("Which tag?"),
    ]);
    bench.run(start("release")).await;
    bench.run(request("yes")).await;
    assert_eq!(ends(&bench).await, [StepEnd::Proven]);
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the file");
    assert_eq!(ends(&bench).await, []);
}

#[tokio::test]
async fn waiting_counts_only_while_nothing_else_happens() {
    let bench = bench(vec![
        report(1, "wait", json!({})),
        change(),
        Turn::Say("changed"),
        done(1),
        report(2, "wait", json!({})),
        Turn::Say("Which tag?"),
    ]);
    bench.run(start("release")).await;
    assert_eq!(ends(&bench).await, [StepEnd::Proven]);
}

#[tokio::test]
async fn stopping_while_the_user_is_asked_leaves_the_step_open() {
    let user = User {
        thinks: Duration::from_millis(300),
        ..User::default()
    };
    let bench = with_release(bench_with(user, vec![report(1, "skip", json!({}))]));
    let handle = bench.core.start(start("release").build()).await;
    let mut handle = handle.expect("it is let in");
    let calls_tool = |event: &RunEvent| matches!(event, RunEvent::ToolDecided { .. });
    until(&mut handle, calls_tool).await;
    handle.cancel();
    assert_eq!(handle.outcome().await, RunOutcome::Cancelled);
    assert_eq!(ends(&bench).await, []);
}
