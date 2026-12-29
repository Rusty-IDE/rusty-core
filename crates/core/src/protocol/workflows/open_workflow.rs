//! How far a chat is with a workflow.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::protocol::{Workflow, WorkflowStep};

/// A workflow and the steps that are behind it.
///
/// It is never saved on its own. It is worked out from the entries of the chat, so it cannot disagree with them. The
/// workflow is the one the user started: a change of its file counts only when it is started again, so an agent cannot make
/// a step easier while it works on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWorkflow {
    /// The workflow.
    pub workflow: Workflow,
    /// The steps that ended, from the first on without gaps.
    pub done: Vec<DoneStep>,
}

/// A step that ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoneStep {
    /// How sure it is.
    pub end: StepEnd,
    /// The values that became known in it, such as the new version. They stay as they are from then on.
    pub values: BTreeMap<String, String>,
}

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepEnd {
    /// The core ran its commands, and all of them passed.
    Proven,
    /// It has no command, but the user agreed.
    Agreed,
    /// It has no command and nobody was asked. Only the agent says that it is done.
    NotProven,
    /// It was left out, and the user agreed.
    Skipped,
}

impl OpenWorkflow {
    /// At its first step.
    pub fn new(workflow: Workflow) -> Self {
        Self {
            workflow,
            done: Vec::new(),
        }
    }

    /// The step to work on. `None` when all are behind it.
    pub fn current(&self) -> Option<&WorkflowStep> {
        self.workflow.steps.get(self.done.len())
    }

    /// Every value that is known.
    pub fn values(&self) -> BTreeMap<String, String> {
        let all = self.done.iter().flat_map(|step| step.values.clone());
        all.collect()
    }
}
