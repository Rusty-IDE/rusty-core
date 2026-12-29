//! Keeps the original of every file a tool changes.

use std::sync::Arc;

use async_trait::async_trait;

use super::Attempt;
use crate::{
    protocol::{Fact, RunScope, WorkspacePath},
    tools::{
        files::file_source::on_its_own_thread, ChangeRefused, FileChange, FileContent, FileError,
        Files, ListQuery, Listing, SearchQuery, SearchResult,
    },
};

/// Stands directly in front of the real files, behind [`AskingFiles`](super::super::AskingFiles), so that no change
/// waits for the user's answer to another one.
pub struct RecordingFiles {
    real: Arc<dyn Files>,
    attempt: Attempt,
}

impl RecordingFiles {
    /// Records changes of these files in this attempt.
    pub fn new(real: Arc<dyn Files>, attempt: Attempt) -> Self {
        Self { real, attempt }
    }
}

#[async_trait]
impl Files for RecordingFiles {
    async fn read(&self, path: &WorkspacePath) -> Result<FileContent, FileError> {
        self.real.read(path).await
    }

    /// Refuses a change whose original cannot be kept.
    async fn change(
        &self,
        changes: &[FileChange],
        scope: &RunScope,
    ) -> Result<Vec<Fact>, ChangeRefused> {
        let _turn = self.attempt.changing.lock().await;
        let (attempt, planned) = (self.attempt.clone(), changes.to_vec());
        let earlier = on_its_own_thread(move || attempt.before_change(&planned)).await?;
        let result = self.real.change(changes, scope).await;
        if result.is_err() {
            let attempt = self.attempt.clone();
            // When this fails too, the log says more than what happened. The file then counts as changed by others.
            drop(on_its_own_thread(move || attempt.change_failed(earlier)).await);
        }
        result
    }

    async fn list(&self, query: &ListQuery, scope: &RunScope) -> Result<Listing, FileError> {
        self.real.list(query, scope).await
    }

    async fn search(
        &self,
        query: &SearchQuery,
        scope: &RunScope,
    ) -> Result<SearchResult, FileError> {
        self.real.search(query, scope).await
    }
}
