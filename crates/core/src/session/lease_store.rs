//! Makes sure only one run uses a conversation.

use std::time::Duration;

use async_trait::async_trait;

use crate::protocol::{ConversationId, RunId, StoreError, Timestamp};

/// How long a lease lasts without being renewed. After a crash the conversation is free again after this time.
pub const LEASE_TIME: Duration = Duration::from_secs(30);

/// How often a run renews its lease, also while it waits or is paused. Two failures in a row are survived.
pub const RENEW_EVERY: Duration = Duration::from_secs(10);

/// Keeps the leases.
///
/// Every implementation must:
/// - give one lease per conversation, even when two processes ask at the same moment;
/// - let an expired lease be taken by another run;
/// - renew a lease that expired but that nobody took, such as after the computer slept;
/// - refuse to renew a lease that was lost. That run then stops without saving.
///
/// Implementation: [`Database`](crate::storage::Database).
#[async_trait]
pub trait LeaseStore: Send + Sync {
    /// Takes the conversation for a run.
    async fn take(&self, conversation: ConversationId, run: RunId) -> Result<Lease, LeaseError>;

    /// Keeps it for longer.
    async fn renew(&self, lease: &Lease) -> Result<Lease, LeaseError>;

    /// The leases that expired and were not given back. Each belongs to a run that broke off.
    async fn expired(&self) -> Result<Vec<Lease>, LeaseError>;

    /// Gives it back.
    async fn release(&self, lease: Lease) -> Result<(), LeaseError>;
}

/// The right to use a conversation, until it expires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// The conversation.
    pub conversation: ConversationId,
    /// The run that holds it.
    pub run: RunId,
    /// When it ends unless renewed.
    pub expires: Timestamp,
}

/// The lease could not be taken, renewed or given back.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LeaseError {
    /// Another run uses the conversation.
    #[error("the conversation is used by another run")]
    InUse {
        /// That run.
        by: RunId,
    },
    /// The lease expired and someone else may have taken it.
    #[error("the lease was lost")]
    Lost,
    /// The store did not work.
    #[error(transparent)]
    Store(#[from] StoreError),
}
