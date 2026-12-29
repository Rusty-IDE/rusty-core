//! How the loop reaches the context.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::protocol::{
    BuildReport, CompactionReport, ContextName, Entry, ModelInfo, ModelInput, ModelRef,
    ReplySettings, RunScope, RunSkills, Section, StoreError, Tokens, ToolName, ToolSpec,
};

/// Everything the model sees in one conversation. The loop knows only these calls.
///
/// Every implementation must:
/// - save an entry before `record` returns;
/// - build the same input for the same history, unless `too_long` is set;
/// - fit the model's window, or return an error;
/// - lower the longest reply it asks for when input and reply together would not fit;
/// - show every pinned entry word for word, whatever was shortened or undone;
/// - never separate a tool call from its result, and give a call that has none one that says it was interrupted.
///
/// Implementations: the core's own, and a fake for tests of the loop.
#[async_trait]
pub trait ConversationContext: Send + Sync {
    /// Adds an entry to the conversation.
    async fn record(&mut self, entry: Entry) -> Result<(), ContextError>;

    /// Builds the input for the next model call. This may take long, because it may compact first.
    async fn next_input(
        &mut self,
        request: InputRequest<'_>,
        scope: &RunScope,
    ) -> Result<BuiltInput, ContextError>;
}

/// What the input is for.
#[derive(Debug, Clone)]
pub struct InputRequest<'a> {
    /// The model that will read it.
    pub model: &'a ModelRef,
    /// What that model can do and how much it accepts.
    pub info: &'a ModelInfo,
    /// Set when the provider refused the previous input as too long. The new one must then be smaller than that one,
    /// or the answer is `ContextError::DoesNotFit`.
    pub too_long: Option<TooLong>,
    /// The tools the model is told about. Their descriptions take up room as well.
    pub tools: &'a [ToolSpec],
    /// How to answer.
    pub settings: ReplySettings,
}

/// The provider refused an input because of its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong {
    /// The limit, when the provider named it. It is remembered for this model.
    pub limit: Option<Tokens>,
}

/// An input, and how it was made.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltInput {
    /// What to send.
    pub input: ModelInput,
    /// How it was built.
    pub report: BuildReport,
    /// How the conversation was shortened, if it was.
    pub compaction: Option<CompactionReport>,
}

/// What a request wants in its context. The gatekeeper turns it into a [`ContextSelection`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextDraft {
    /// The context to use.
    pub name: ContextName,
    /// What the app adds, such as the open file.
    pub parts: Vec<DraftPart>,
}

/// Text an app adds to the context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftPart {
    /// The text.
    pub section: Section,
    /// Leave the part out when the pass refuses this tool.
    pub needs: Option<ToolName>,
}

/// What goes into the context, as decided by the gatekeeper. Fixed for the whole run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSelection {
    /// The context to use.
    pub name: ContextName,
    /// The skills, unless the run has no tools.
    pub skills: Option<RunSkills>,
    /// What the app added and the gatekeeper kept.
    pub parts: Vec<Section>,
}

/// The context could not do its work.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ContextError {
    /// Even the shortest form does not fit the model. Pinned messages are never shortened.
    #[error("the conversation does not fit the model, even when shortened. Remove some pins or use a model with a larger window")]
    DoesNotFit,
    /// A part or context is missing or wrong.
    #[error("the context cannot be built: {0}")]
    BadPart(String),
    /// The conversation could not be saved or loaded.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The run was cancelled.
    #[error("cancelled")]
    Cancelled,
}
