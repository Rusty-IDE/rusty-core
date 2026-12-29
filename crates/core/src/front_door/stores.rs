//! The places where the core keeps things.

use std::sync::Arc;

use crate::{
    context::conversation::ConversationStore,
    protocol::EventStore,
    session::{ChatRemover, LeaseStore},
    storage::Database,
};

/// Every store the core needs, for one project.
///
/// All four are one database file, `.rusty/chats/chats.db` in the project, which Git ignores. A chat then stays with
/// its project, and deleting one is a single step.
#[derive(Clone)]
pub struct Stores {
    /// Conversations.
    pub conversations: Arc<dyn ConversationStore>,
    /// What happened in each run.
    pub events: Arc<dyn EventStore>,
    /// Who uses which conversation.
    pub leases: Arc<dyn LeaseStore>,
    /// Deletes whole chats.
    pub remover: Arc<dyn ChatRemover>,
}

impl From<Database> for Stores {
    fn from(database: Database) -> Self {
        let database = Arc::new(database);
        Self {
            conversations: database.clone(),
            events: database.clone(),
            leases: database.clone(),
            remover: database,
        }
    }
}
