//! Where run events are kept.

use async_trait::async_trait;

use crate::protocol::{ConversationId, RunEvent, RunId, SavedEvent, Sequence, Timestamp, Usage};

/// Keeps the events of every run.
///
/// Every implementation must:
/// - give each run the sequences 1, 2, 3, without gaps;
/// - refuse an event after the last one of a run;
/// - return from `append` only when the event is safe on disk;
/// - never change or remove an event. Only deleting the whole chat removes them, through
///   [`ChatRemover`](crate::session::ChatRemover);
/// - save the format version with each event, as [`FormatVersion`](crate::protocol::FormatVersion) says.
///
/// Implementation: [`Database`](crate::storage::Database).
#[async_trait]
pub trait EventStore: Send + Sync {
    /// Saves an event and returns it as saved.
    async fn append(&self, run: RunId, event: &RunEvent) -> Result<SavedEvent, StoreError>;

    /// The events after `after`, oldest first. An unknown run has none.
    async fn read(&self, run: RunId, after: Sequence) -> Result<Vec<SavedEvent>, StoreError>;

    /// Every run of the project, those of sub-agents included, the last one first.
    async fn runs(&self) -> Result<Vec<RunSummary>, StoreError>;
}

/// A run as shown in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSummary {
    /// The run.
    pub run: RunId,
    /// The chat it belongs to.
    pub conversation: ConversationId,
    /// The chat that started it, for a sub-agent.
    pub parent: Option<ConversationId>,
    /// The message it began with. Empty when there is none, such as in a run that was refused.
    pub task: String,
    /// The provider and the model, as `provider/model`. `None` until one was picked.
    pub model: Option<String>,
    /// When it began.
    pub started: Timestamp,
    /// When it was over. `None` while it works, or when the app was closed meanwhile.
    pub ended: Option<Timestamp>,
    /// How it ended: `Rejected`, or the name of a [`RunOutcome`](crate::protocol::RunOutcome).
    pub outcome: Option<String>,
    /// How often the model of the run was asked.
    pub model_calls: u64,
    /// How many tools it used, refused ones included.
    pub tool_calls: u64,
    /// What it used, without its sub-agents. Thinking is not known apart, and no cost means that no provider said one.
    pub usage: Usage,
}

/// Saving or loading failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// Someone else saved first. Load again before saving.
    #[error("the saved data changed in the meantime")]
    OutOfDate,
    /// A newer version of the core saved this.
    #[error("the data was saved by a newer version")]
    NewerFormat,
    /// The stored data cannot be read.
    #[error("the stored data is damaged: {0}")]
    Damaged(String),
    /// The disk or database did not work. Trying again may help.
    #[error("the store is not available: {0}")]
    Unavailable(String),
}
