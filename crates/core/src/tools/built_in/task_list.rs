//! The tool for the agent's own task list.

use std::time::Duration;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    protocol::{
        Access, Fact, RunScope, TaskItem, TaskState, Timeout, ToolName, ToolOutcome, ToolProblem,
    },
    tools::{ToolAbout, TypedTool},
};

/// How long a list can be. A longer one is no plan any more, and the model pays for it each time it writes it.
const MOST_TASKS: usize = 40;

/// Sets the task list. It keeps nothing: the facts of the chat hold the list.
pub struct TaskList;

/// The whole list.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tasks {
    /// All tasks in order, also those that are done. This replaces the list from before.
    tasks: Vec<NewTask>,
}

/// One task.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTask {
    /// What to do, so that one can see when it is done.
    #[serde(alias = "content")]
    text: String,
    /// How far it is.
    state: TaskState,
}

#[async_trait]
impl TypedTool for TaskList {
    type Arguments = Tasks;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("task_list".into()),
            description: "Sets your task list, which is your plan for the request and what the user sees of it. Send the \
                          whole list each time: before you begin, when a task is done, and when the plan changes. You \
                          cannot finish while a task is open or started. When you have to stop and ask the user first, \
                          set that task to waiting."
                .into(),
            access: vec![Access::KeepNotes],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(10)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, Tasks { tasks }: Tasks, _: &RunScope) -> ToolOutcome {
        let problem = if tasks.len() > MOST_TASKS {
            Some(format!(
                "A list has at most {MOST_TASKS} tasks. Put small ones together."
            ))
        } else if tasks.iter().any(|task| task.text.trim().is_empty()) {
            Some("Every task needs a text.".into())
        } else {
            None
        };
        if let Some(text) = problem {
            return ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: format!("The list was not changed. {text}"),
                facts: Vec::new(),
            };
        }
        let done = tasks.iter().filter(|task| task.state == TaskState::Done);
        let text = format!(
            "The list is set. {} of {} are done.",
            done.count(),
            tasks.len()
        );
        let tasks = tasks.into_iter().map(|task| TaskItem {
            text: task.text.trim().into(),
            state: task.state,
        });
        ToolOutcome::Done {
            text,
            facts: vec![Fact::TasksSet {
                tasks: tasks.collect(),
            }],
        }
    }
}
