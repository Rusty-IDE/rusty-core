//! The finish checks of the core.

use crate::{
    protocol::{CaseStatus, CheckCovers, CheckRanResult, CheckResult, Fact, TaskItem, TaskState},
    run::{CasesClosed, FinishCheck, NoFailedCheck, TasksDone, TasksNotDropped, WorkDone},
    test_support::{path, run_scope},
};

/// What the check says, or `None` when it does not apply. Empty when it passes.
async fn said(check: &dyn FinishCheck, facts: &[Fact]) -> Option<String> {
    let work = WorkDone {
        requests: &[],
        facts,
        workflow: None,
        answer: "Everything is done.",
    };
    if !check.applies(&work) {
        return None;
    }
    match check.check(&work, &run_scope()).await {
        CheckResult::Passed => Some(String::new()),
        CheckResult::NotFinished { text } => Some(text),
        CheckResult::CouldNotRun(why) => panic!("{why:?}"),
    }
}

fn tasks(states: &[TaskState]) -> Fact {
    let task = |(number, state): (usize, &TaskState)| TaskItem {
        text: format!("task {number}"),
        state: *state,
    };
    let tasks = states.iter().enumerate().map(task).collect();
    Fact::TasksSet { tasks }
}

#[tokio::test]
async fn open_tasks_are_named() {
    use TaskState::{Cancelled, Done, Open, Started, Waiting};
    let check = TasksDone::default();
    assert_eq!(said(&check, &[]).await, None);
    assert_eq!(said(&check, &[tasks(&[])]).await, None);
    let text = said(&check, &[tasks(&[Done, Open, Started, Cancelled])]).await;
    let text = text.expect("it applies");
    assert!(
        text.contains(":\n- task 1\n- task 2\nDo them now"),
        "{text}"
    );
    // Whoever waits for the user has to stop, with the rest still open.
    let waits = said(&check, &[tasks(&[Done, Waiting, Open])]).await;
    assert_eq!(waits, Some(String::new()));
    // Only the latest list counts.
    let facts = [tasks(&[Open]), tasks(&[Done, Cancelled])];
    assert_eq!(said(&check, &facts).await, Some(String::new()));
}

#[tokio::test]
async fn dropped_tasks_are_named() {
    use TaskState::{Cancelled, Done, Open, Waiting};
    let check = TasksNotDropped::default();
    assert!(check.sends_back_once());
    assert_eq!(said(&check, &[]).await, None);
    let text = said(&check, &[tasks(&[Done, Cancelled, Cancelled])]).await;
    let text = text.expect("it applies");
    assert!(text.contains(":\n- task 1\n- task 2\nOpen"), "{text}");
    // A changed plan, a task that needs the user, and a list that is fine again.
    for fine in [
        vec![tasks(&[Done, Cancelled])],
        vec![tasks(&[Waiting, Cancelled])],
        vec![tasks(&[Open, Open])],
        vec![tasks(&[Cancelled]), tasks(&[Done])],
    ] {
        assert_eq!(said(&check, &fine).await, Some(String::new()), "{fine:?}");
    }
}

fn ran(name: &str, project: &str, result: CheckRanResult, covers: CheckCovers) -> Fact {
    Fact::CheckRan {
        name: name.into(),
        project: path(project),
        result,
        covers,
    }
}

/// What happened, and what is said about it.
fn stories() -> Vec<(Vec<Fact>, &'static str)> {
    use {
        CheckCovers::{Everything, Part},
        CheckRanResult::{Failed, Passed},
    };
    let test = |result, covers| ran("test", "app", result, covers);
    let still = "- test in app\n";
    vec![
        (vec![test(Passed, Part)], ""),
        (vec![test(Failed, Everything)], still),
        (vec![test(Failed, Everything), test(Passed, Everything)], ""),
        (vec![test(Failed, Everything), test(Passed, Part)], still),
        (
            vec![
                test(Failed, Everything),
                test(Failed, Part),
                test(Passed, Part),
            ],
            still,
        ),
        (vec![test(Failed, Part), test(Passed, Part)], ""),
        (vec![test(Failed, Part), test(Passed, Everything)], ""),
        (vec![test(Passed, Everything), test(Failed, Part)], still),
        (
            vec![
                test(Failed, Everything),
                ran("test", "web", Passed, Everything),
            ],
            still,
        ),
        (
            vec![
                test(Failed, Everything),
                ran("lint", "app", Passed, Everything),
            ],
            still,
        ),
    ]
}

#[tokio::test]
async fn a_failed_check_has_to_pass_again() {
    let check = NoFailedCheck::default();
    assert_eq!(said(&check, &[]).await, None);
    for (facts, expected) in stories() {
        let text = said(&check, &facts).await.expect("it applies");
        assert_eq!(text.is_empty(), expected.is_empty(), "{facts:?}");
        assert!(text.contains(expected), "{text}");
    }
}

#[tokio::test]
async fn an_open_investigation_is_named() {
    use CaseStatus::{Concluded, Open, Paused};
    let saved = |case: &str, status| Fact::CaseSaved {
        case: case.into(),
        status,
    };
    let check = CasesClosed::default();
    assert_eq!(said(&check, &[]).await, None);
    let closed = [saved("a", Open), saved("a", Concluded), saved("b", Paused)];
    assert_eq!(said(&check, &closed).await, Some(String::new()));
    let facts = [saved("a", Concluded), saved("a", Open), saved("b", Open)];
    let text = said(&check, &facts).await.expect("it applies");
    assert!(text.contains("still open: a, b."), "{text}");
}
