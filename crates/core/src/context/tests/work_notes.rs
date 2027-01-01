//! What a chat has worked on.

use std::collections::BTreeMap;

use super::support::{opened, read, result, user, Talk};
use crate::{
    context::compose::work_notes,
    protocol::{
        DoneStep, Entry, Fact, FilePart, FileVersion, GoalChange, GoalReview, GoalVerdict, StepEnd,
        TaskItem, TaskState, WorkNotes, Workflow, WorkflowName, WorkflowStep,
    },
    test_support::{fake_model, path},
};

async fn notes(entries: Vec<Entry>) -> String {
    let mut talk = Talk::new(100_000, fake_model::fails()).await;
    talk.add_all(entries).await;
    work_notes(talk.saved().await.iter()).to_string()
}

fn searched(text: &str) -> Fact {
    Fact::Searched { text: text.into() }
}

fn task(state: TaskState) -> Fact {
    Fact::TasksSet {
        tasks: vec![TaskItem {
            text: "do it".into(),
            state,
        }],
    }
}

#[tokio::test]
async fn they_come_from_the_facts() {
    let lines = FilePart::Lines { from: 3, to: 9 };
    let changed = Fact::FileChanged {
        path: path("a.rs"),
        version: FileVersion("2".into()),
    };
    let first = vec![
        read("a.rs", lines),
        read("b.rs", FilePart::Whole),
        searched("x"),
        searched("y"),
    ];
    let second = vec![
        read("a.rs", lines),
        changed,
        searched("x"),
        task(TaskState::Open),
    ];
    let third = vec![
        task(TaskState::Done),
        Fact::FileDeleted { path: path("c.rs") },
    ];
    let entries = vec![
        user("go"),
        result("1", "", first),
        result("2", "", second),
        opened("4", "refactor", "How to refactor."),
        result("3", "", third),
    ];
    assert_eq!(
        notes(entries).await,
        "Task list at that time:\n- [done] do it\nFiles read or changed, the latest first:\n- c.rs (changed)\n\
         - a.rs (changed, lines 3-9)\n- b.rs\nSearched for: x; y\nHow to refactor.\n"
    );
}

#[tokio::test]
async fn only_the_latest_files_and_searches_are_named() {
    let files = (0..40).map(|number| read(&format!("{number}.rs"), FilePart::Whole));
    let searches = (0..20).map(|number| searched(&format!("s{number}.")));
    let text = notes(vec![result("1", "", files.chain(searches).collect())]).await;
    assert_eq!(text.matches(".rs").count(), 30);
    assert!(text.contains("- 39.rs\n") && !text.contains("- 9.rs\n"));
    assert!(text.contains("s19.; ") && !text.contains("s9."));
}

#[tokio::test]
async fn notes_of_an_old_chat_are_carried_over() {
    let earlier = WorkNotes {
        searches: vec!["old".into()],
        ..WorkNotes::default()
    };
    let text = notes(vec![
        Entry::CarriedOver(Box::new(earlier)),
        result("1", "", vec![searched("new")]),
    ])
    .await;
    assert_eq!(text, "Searched for: new; old\n");
}

#[tokio::test]
async fn an_open_workflow_is_told_with_its_step_and_a_finished_one_is_not() {
    let step = |title: &str| WorkflowStep {
        title: title.into(),
        text: format!("Do {title}."),
        proofs: Vec::new(),
        asks_user: false,
    };
    let workflow = Workflow {
        name: WorkflowName("release".into()),
        title: "Release".into(),
        about: "Be careful.".into(),
        steps: vec![step("one"), step("two")],
    };
    let ended = || {
        let values = BTreeMap::new();
        let end = StepEnd::NotProven;
        result(
            "1",
            "",
            vec![Fact::WorkflowStepEnded(DoneStep::new(end, values))],
        )
    };
    let mut entries = vec![Entry::WorkflowStarted(workflow), ended()];
    let text = notes(entries.clone()).await;
    for part in [
        "Be careful.",
        "1. one (done, but not proven)\n2. two (now)",
        "Step 2 of 2: two\n\nDo two.",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    entries.push(ended());
    assert_eq!(notes(entries.clone()).await, "");
    entries.truncate(2);
    entries.push(Entry::WorkflowLeft);
    assert_eq!(notes(entries).await, "");
}

#[tokio::test]
async fn an_open_goal_is_told_with_its_last_review_and_a_reached_one_is_not() {
    let reviewed = |verdict, text: &str| {
        let text = text.into();
        Entry::Goal(GoalChange::Reviewed(GoalReview { verdict, text }))
    };
    let mut entries = vec![
        user("before"),
        Entry::Goal(GoalChange::Set),
        user("all errors have a code"),
        reviewed(GoalVerdict::Nearer, "Two are missing."),
        user("without tests"),
        reviewed(GoalVerdict::NotNearer, "One is missing."),
    ];
    let text = notes(entries.clone()).await;
    for part in [
        "<goal>\nall errors have a code\n</goal>",
        "<message>\nwithout tests\n</message>",
        "One is missing.",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("before") && !text.contains("Two are missing."));
    entries.push(reviewed(GoalVerdict::Done, "All have one."));
    assert_eq!(notes(entries).await, "");
}
