//! What a core is made of.

use std::sync::{Arc, PoisonError, RwLock};

use super::Stores;
use crate::{
    analysis::ProjectAnalysis,
    context::{conversation::OldChats, conversation::StoredConversation, Contexts},
    mcp::OpenServers,
    models::{Integration, ModelCatalog},
    protocol::{
        AskUser, Clock, ConversationId, Credentials, Detail, EventStore, IntegrationName,
        ModelError, StoreError, WorkRater,
    },
    run::FinishCheck,
    session::{ActiveRuns, RememberingApprover},
    tools::{KeptOutputs, LastingJobs, ToolSource, WorkspaceFolder},
};

/// Everything all runs share, from when the core is built until the app closes. Anything else belongs to one run.
pub(super) struct CoreParts {
    pub credentials: Arc<dyn Credentials>,
    pub stores: Stores,
    pub workspace: WorkspaceFolder,
    pub integrations: RwLock<Vec<Arc<dyn Integration>>>,
    pub tools: Vec<Arc<dyn ToolSource>>,
    /// Knows the project. For the finish check, which each run gets for its own changes.
    pub analysis: Option<Arc<dyn ProjectAnalysis>>,
    /// Rates the work of requests that say Auto.
    pub rater: Option<Arc<dyn WorkRater>>,
    /// The MCP servers that are connected.
    pub mcp_servers: OpenServers,
    /// Those that are the same for every run.
    pub finish_checks: Vec<Arc<dyn FinishCheck>>,
    pub old_chats: Option<Arc<dyn OldChats>>,
    pub clock: Arc<dyn Clock>,
    /// The runs that work now.
    pub active: ActiveRuns,
    /// Where runs save their events, so that whoever follows a run sees them.
    pub events: Arc<dyn EventStore>,
    /// Answers the questions of the agent.
    pub user: Arc<dyn AskUser>,
    /// Remembers what the user allowed for a chat.
    pub approver: Arc<RememberingApprover>,
    /// The full output of commands whose answer was shortened, so that a chat finds it in a later run too.
    pub outputs: Arc<KeptOutputs>,
    /// Background jobs that go on after the run that started them.
    pub lasting_jobs: LastingJobs,
    /// Opens conversations. Knows the limits it learned from providers.
    pub contexts: Arc<Contexts>,
    /// The models of each account, for a few minutes.
    pub catalog: ModelCatalog,
}

impl CoreParts {
    /// The integration with this name.
    pub fn integration(&self, name: &IntegrationName) -> Result<Arc<dyn Integration>, ModelError> {
        let known = self.integrations.read();
        let known = known.unwrap_or_else(PoisonError::into_inner);
        let found = known.iter().find(|known| known.name() == name).cloned();
        let unknown = || {
            let text = format!("{} is not set up", name.0);
            ModelError::ModelNotAvailable(Detail { text })
        };
        found.ok_or_else(unknown)
    }

    /// Adds an integration, or replaces the one with its name. Nothing that is remembered about the old one is used again.
    pub fn connect(&self, new: Arc<dyn Integration>) {
        self.catalog.forget(new.name());
        let known = self.integrations.write();
        let mut known = known.unwrap_or_else(PoisonError::into_inner);
        known.retain(|old| old.name() != new.name());
        known.push(new);
    }

    /// Loads a chat. One from before this core is converted the first time.
    pub async fn chat(&self, chat: ConversationId) -> Result<StoredConversation, StoreError> {
        let known = self.stores.conversations.load(chat).await?;
        let Some(old_chats) = self.old_chats.as_ref().filter(|_| known.entries.is_empty()) else {
            return Ok(known);
        };
        let Some(old) = old_chats.convert(chat).await? else {
            return Ok(known);
        };
        self.stores.conversations.import(chat, old).await?;
        self.stores.conversations.load(chat).await
    }
}
