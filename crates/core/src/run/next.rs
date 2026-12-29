//! What comes after a step.

use crate::protocol::{ContextError, ModelInput, RunOutcome, StoreError, ToolCallRequest};

/// The step that comes next, with what it needs from the one before.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Next {
    /// Start another turn.
    PrepareTurn,
    /// Send this to the model.
    AskModel(Box<ModelInput>),
    /// Run the tools it asked for.
    RunTools(Vec<ToolCallRequest>),
    /// See whether the work is done.
    CheckFinish,
    /// End the run like this.
    Finish(RunOutcome),
}

/// Something that happened could not be saved. The run ends, because work nobody recorded could not be explained.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("what happened could not be saved: {0}")]
pub(super) struct NotSaved(String);

impl From<StoreError> for NotSaved {
    fn from(error: StoreError) -> Self {
        Self(error.to_string())
    }
}

impl From<ContextError> for NotSaved {
    fn from(error: ContextError) -> Self {
        Self(error.to_string())
    }
}
