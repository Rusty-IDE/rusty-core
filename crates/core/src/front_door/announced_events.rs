//! Shows every event as soon as it is saved.

use std::sync::Arc;

use async_trait::async_trait;

use crate::{
    protocol::{EventStore, RunEvent, RunId, RunSummary, SavedEvent, Sequence, StoreError, Update},
    session::ActiveRuns,
};

/// The [`EventStore`] that everything in a run writes to. What the app sees is always saved already, so nothing shown can
/// be missing later.
pub(super) struct AnnouncedEvents {
    pub store: Arc<dyn EventStore>,
    pub active: ActiveRuns,
}

#[async_trait]
impl EventStore for AnnouncedEvents {
    async fn append(&self, run: RunId, event: &RunEvent) -> Result<SavedEvent, StoreError> {
        let saved = self.store.append(run, event).await?;
        self.active.show(run, Update::Saved(saved.clone()));
        Ok(saved)
    }

    async fn read(&self, run: RunId, after: Sequence) -> Result<Vec<SavedEvent>, StoreError> {
        self.store.read(run, after).await
    }

    async fn runs(&self) -> Result<Vec<RunSummary>, StoreError> {
        self.store.runs().await
    }
}
