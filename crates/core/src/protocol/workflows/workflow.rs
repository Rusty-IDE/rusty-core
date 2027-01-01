//! Work that is repeated, as the user wrote it down.

use serde::{Deserialize, Serialize};

use crate::protocol::{WorkflowName, WorkspacePath};

/// A workflow file, read. Says what must be true after each step, and not how to get there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// The name of its file, without the ending.
    pub name: WorkflowName,
    /// What people call it.
    pub title: String,
    /// What counts for all steps, in the words of the user. May be empty.
    pub about: String,
    /// What to do, in order. Never empty.
    pub steps: Vec<WorkflowStep>,
}

/// One step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowStep {
    /// Its heading.
    pub title: String,
    /// What to do, in the words of the user.
    pub text: String,
    /// The step is done only when all of these pass. Without any, nothing proves it.
    pub proofs: Vec<Proof>,
    /// Whether the user has to agree before the next step opens.
    pub asks_user: bool,
}

/// A command that shows whether a step is done: it must end with exit code 0.
///
/// `{name}` in an argument stands for a value that is known only during the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    /// The program.
    pub program: String,
    /// Its arguments.
    pub arguments: Vec<String>,
    /// The folder to run it in.
    pub folder: WorkspacePath,
}

/// What the user wants with workflows in a chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkflowChoice {
    /// Begin this one, at its first step.
    Start(WorkflowName),
    /// Begin this one. The app wrote it, such as from the tasks of a specified change.
    StartText {
        /// What it is called. It has no file of that name.
        name: WorkflowName,
        /// The same as such a file would hold.
        text: String,
    },
    /// Give up the open one.
    Leave,
}
