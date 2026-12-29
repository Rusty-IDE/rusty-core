//! Whether the agent did everything on its own task list.

use async_trait::async_trait;

use crate::{
    protocol::{CheckName, CheckResult, Fact, RunScope, TaskItem, TaskState},
    run::{FinishCheck, WorkDone},
};

/// Passes when no task is open, or when one waits for the user, because then the agent has to stop. Applies only when the
/// agent has made a list.
///
/// An agent can cancel a task instead of doing it. [`TasksNotDropped`](super::TasksNotDropped) looks at that.
pub struct TasksDone(CheckName);

impl Default for TasksDone {
    fn default() -> Self {
        Self(CheckName("tasks_done".into()))
    }
}

#[async_trait]
impl FinishCheck for TasksDone {
    fn name(&self) -> &CheckName {
        &self.0
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        !tasks(work).is_empty()
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let is_open = |task: &&TaskItem| matches!(task.state, TaskState::Open | TaskState::Started);
        let waits = |task: &TaskItem| task.state == TaskState::Waiting;
        if tasks(work).iter().any(waits) {
            return CheckResult::Passed;
        }
        let open = tasks(work).iter().filter(is_open);
        let open: Vec<_> = open.map(|task| format!("- {}", task.text)).collect();
        if open.is_empty() {
            return CheckResult::Passed;
        }
        CheckResult::NotFinished {
            text: format!(
                "These tasks on your list are not done:\n{}\nDo them now. If one is done already, update the list. If you \
                 need the user first, set that task to waiting.",
                open.join("\n")
            ),
        }
    }
}

/// The list as it was last set.
pub(super) fn tasks<'a>(work: &WorkDone<'a>) -> &'a [TaskItem] {
    let set = |fact: &'a Fact| {
        if let Fact::TasksSet { tasks } = fact {
            Some(tasks.as_slice())
        } else {
            None
        }
    };
    work.facts.iter().rev().find_map(set).unwrap_or_default()
}
