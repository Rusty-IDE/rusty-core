//! Deletes a whole chat.

use async_trait::async_trait;

use crate::protocol::{ConversationId, RunId, StoreError};

/// Deletes chats. The only thing in the core that removes what was saved.
///
/// Every implementation must, in one step that happens completely or not at all:
/// - refuse while a run holds the conversation's lease;
/// - delete the conversation, those of its sub-agents, and the events of all their runs;
/// - give the freed space back to the disk, not only mark it as free.
///
/// This is why chats, events and leases have to be in the same database.
///
/// Implementation: [`Database`](crate::storage::Database).
#[async_trait]
pub trait ChatRemover: Send + Sync {
    /// Deletes a chat for good. Does nothing when it does not exist.
    async fn delete(&self, conversation: ConversationId) -> Result<(), DeleteError>;
}

/// The chat was not deleted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeleteError {
    /// A run uses it. Cancel that run first.
    #[error("the chat is used by a run")]
    InUse {
        /// That run.
        by: RunId,
    },
    /// The store did not work.
    #[error(transparent)]
    Store(#[from] StoreError),
}
