//! Whether the agent gave up on its own task list.

use async_trait::async_trait;

use super::tasks_done::tasks;
use crate::{
    protocol::{CheckName, CheckResult, RunScope, TaskState},
    run::{FinishCheck, WorkDone},
};

/// Passes when the agent did at least as many tasks as it cancelled, or when one waits for the user.
///
/// An agent that gives up seldom goes in circles first. It cancels what is left and answers. In the saved sessions of the
/// old core, 51 of the 64 that cancelled more than they did also said that the work was not done.
///
/// It sends the agent back only once, because a plan may really have changed. The user reads about it either way.
///
/// Known weakness: a task that is left out of a new list, and not cancelled, is not noticed.
pub struct TasksNotDropped(CheckName);

impl Default for TasksNotDropped {
    fn default() -> Self {
        Self(CheckName("tasks_not_dropped".into()))
    }
}

#[async_trait]
impl FinishCheck for TasksNotDropped {
    fn name(&self) -> &CheckName {
        &self.0
    }

    fn sends_back_once(&self) -> bool {
        true
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        !tasks(work).is_empty()
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let all = tasks(work);
        let count = |state| all.iter().filter(|task| task.state == state).count();
        if count(TaskState::Cancelled) <= count(TaskState::Done) || count(TaskState::Waiting) > 0 {
            return CheckResult::Passed;
        }
        let cancelled = all.iter().filter(|task| task.state == TaskState::Cancelled);
        let cancelled: Vec<_> = cancelled.map(|task| format!("- {}", task.text)).collect();
        CheckResult::NotFinished {
            text: format!(
                "You cancelled more tasks than you did:\n{}\nOpen those again that the request needs, and do them now. For \
                 the others, say in your answer why they are not needed. If only the user can help, set that task to \
                 waiting and say what you need.",
                cancelled.join("\n")
            ),
        }
    }
}
