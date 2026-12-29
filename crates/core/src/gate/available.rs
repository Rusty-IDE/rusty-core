//! What exists, so the gatekeeper can check a request against it.

use crate::protocol::{
    AutoChoice, CheckName, FoundModel, Limits, ModelRef, OpenGoal, OpenWorkflow, Reason, RunPass,
    RunSkills, ToolSpec,
};

/// Everything a request may refer to. The front door gathers it, so the gatekeeper needs no I/O of its own.
#[derive(Debug, Clone)]
pub struct Available {
    /// The models the request names, the small one included.
    pub models: Vec<AvailableModel>,
    /// Whether a request may say Auto.
    pub auto: AutoChoice,
    /// The tools that can be used.
    pub tools: Vec<ToolSpec>,
    /// The skills to start with, or why they cannot be used.
    pub skills: Result<RunSkills, Reason>,
    /// The workflow to work on, or why it cannot be started.
    pub workflow: Result<Option<OpenWorkflow>, Reason>,
    /// The goal to work on.
    pub goal: Option<OpenGoal>,
    /// The finish checks that exist.
    pub finish_checks: Vec<CheckName>,
    /// What could not be reached, such as a source of tools. The run starts without it, and the user is told.
    pub missing: Vec<Reason>,
    /// The run that asks, for a sub-agent.
    pub parent: Option<ParentRun>,
}

impl Available {
    /// What is known about a model.
    pub fn model(&self, wanted: &ModelRef) -> Option<&AvailableModel> {
        self.models
            .iter()
            .find(|known| known.model.same_model(wanted))
    }
}

/// A model a request names.
#[derive(Debug, Clone)]
pub struct AvailableModel {
    /// The model.
    pub model: ModelRef,
    /// What is known about it.
    pub found: FoundModel,
    /// Whether its credential is stored. It may still turn out to be too old.
    pub signed_in: bool,
    /// Whether the cost of a call is known. Without it a cost limit cannot work.
    pub cost_known: bool,
}

/// The run a sub-agent is started from.
#[derive(Debug, Clone)]
pub struct ParentRun {
    /// What it may do.
    pub pass: RunPass,
    /// What is left of its limits at this moment.
    pub left: Limits,
}
