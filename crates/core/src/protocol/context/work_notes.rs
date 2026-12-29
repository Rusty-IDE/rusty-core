//! What a chat has worked on, in a form that survives shortening.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::protocol::{FilePart, OpenGoal, OpenWorkflow, WorkspacePath};

/// The open tasks, and what was already explored.
///
/// It is never saved on its own. The context works it out from the facts in the saved entries, which stay complete
/// after shortening, so it cannot disagree with them. The model reads it with a summary.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WorkNotes {
    /// The task list as it was last set.
    pub tasks: Vec<TaskItem>,
    /// Files that were read or changed, the latest first. Where things are, not what they say.
    pub files: Vec<FileNote>,
    /// What was searched for, the latest first.
    pub searches: Vec<String>,
    /// What the model read when it opened the open skill. `None` while the one the user chose was never left.
    pub skill: Option<String>,
    /// The workflow the user started last, also when all its steps are done. `None` when they gave it up.
    #[serde(default)]
    pub workflow: Option<OpenWorkflow>,
    /// The goal the user set last, also when it is reached. `None` when they gave it up.
    #[serde(default)]
    pub goal: Option<OpenGoal>,
}

/// One task of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    /// What to do.
    pub text: String,
    /// How far it is.
    pub state: TaskState,
}

/// How far a task is.
///
/// The other names are those in chats saved earlier, and those that models often use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// Not started.
    #[serde(alias = "Open", alias = "pending")]
    Open,
    /// Being worked on.
    #[serde(alias = "Started", alias = "in_progress")]
    Started,
    /// Finished and checked.
    #[serde(alias = "Done", alias = "completed")]
    Done,
    /// The user has to answer or do something first.
    Waiting,
    /// Not needed any more.
    #[serde(alias = "Cancelled")]
    Cancelled,
}

/// What happened to one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileNote {
    /// The file.
    pub path: WorkspacePath,
    /// The parts that were read.
    pub read: Vec<FilePart>,
    /// Whether it was changed.
    pub changed: bool,
}
