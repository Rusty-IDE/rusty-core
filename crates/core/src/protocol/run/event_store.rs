//! Where run events are kept.

use async_trait::async_trait;

use crate::protocol::{RunEvent, RunId, SavedEvent, Sequence};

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
