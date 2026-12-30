//! Makes [`Files`] from the three things in which the disk and virtual mode differ.

use std::{collections::BTreeSet, panic::resume_unwind};

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use super::{
    find_lines::find_lines, walk::Selection, ChangeRefused, EntryKind, FileChange, FileContent,
    FileError, Files, ListEntry, ListQuery, Listing, SearchQuery, SearchResult,
};
use crate::protocol::{Fact, RunScope, WorkspacePath};

/// The largest file a tool may read, in bytes.
const LARGEST: u64 = 10 * 1024 * 1024;

/// The largest file a search looks into, in bytes. Larger ones are data or generated.
const LARGEST_TO_SEARCH: u64 = 2 * 1024 * 1024;

/// Every line that the query wants. It may wait for the disk for long.
pub(super) fn find_in(
    source: &impl FileSource,
    query: &SearchQuery,
    cancel: &CancellationToken,
) -> Result<SearchResult, FileError> {
    let selection = Selection::new(&query.folder, None, &query.only)?;
    let entries = source.entries(&selection, cancel)?;
    let files = entries
        .into_iter()
        .filter(|entry| entry.kind == EntryKind::File);
    let texts = files.filter_map(|file| {
        let text = source.text(&file.path, LARGEST_TO_SEARCH).ok()?;
        Some((file.path, text))
    });
    find_lines(texts, query, cancel)
}

/// One kind of files. These functions may wait for the disk. Clones share the same files.
pub trait FileSource: Clone + Send + Sync + 'static {
    /// What is in a file of at most `largest` bytes.
    fn text(&self, path: &WorkspacePath, largest: u64) -> Result<String, FileError>;

    /// The files and folders that are selected.
    fn entries(
        &self,
        selection: &Selection,
        cancel: &CancellationToken,
    ) -> Result<BTreeSet<ListEntry>, FileError>;

    /// Makes all changes or none.
    fn change_all(&self, changes: &[FileChange]) -> Result<Vec<Fact>, ChangeRefused>;
}

#[async_trait]
impl<S: FileSource> Files for S {
    async fn read(&self, path: &WorkspacePath) -> Result<FileContent, FileError> {
        let (source, path) = (self.clone(), path.clone());
        let text = on_its_own_thread(move || source.text(&path, LARGEST)).await?;
        Ok(FileContent::new(text))
    }

    async fn change(
        &self,
        changes: &[FileChange],
        _: &RunScope,
    ) -> Result<Vec<Fact>, ChangeRefused> {
        let (source, changes) = (self.clone(), changes.to_vec());
        on_its_own_thread(move || source.change_all(&changes)).await
    }

    async fn list(&self, query: &ListQuery, scope: &RunScope) -> Result<Listing, FileError> {
        let (source, cancel) = (self.clone(), scope.cancel.clone());
        let selection = Selection::new(&query.folder, Some(query.levels), &query.only)?;
        let found = on_its_own_thread(move || source.entries(&selection, &cancel)).await?;
        Ok(Listing {
            left_out: found.len().saturating_sub(query.limit),
            entries: found.into_iter().take(query.limit).collect(),
        })
    }

    async fn search(
        &self,
        query: &SearchQuery,
        scope: &RunScope,
    ) -> Result<SearchResult, FileError> {
        let (source, cancel, query) = (self.clone(), scope.cancel.clone(), query.clone());
        on_its_own_thread(move || find_in(&source, &query, &cancel)).await
    }
}

/// Runs work that waits for the disk where it holds up nothing else. A crash goes on to the caller.
pub(super) async fn on_its_own_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let done = tokio::task::spawn_blocking(work).await;
    done.unwrap_or_else(|crash| resume_unwind(crash.into_panic()))
}
