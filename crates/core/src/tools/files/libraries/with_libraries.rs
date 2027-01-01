//! Files with the libraries of the project beside them.

use std::sync::Arc;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use super::{find_library::Found, Libraries};
use crate::{
    protocol::{Fact, RunScope, WorkspacePath},
    tools::files::{
        file_source::on_its_own_thread, ChangeRefused, FileChange, FileContent, FileError, Files,
        ListQuery, Listing, SearchQuery, SearchResult,
    },
};

/// What a path into a library begins with.
const LIBRARY: &str = "library:";

/// Follows paths into libraries, and leaves all others to the real files.
pub struct WithLibraries {
    real: Arc<dyn Files>,
    libraries: Arc<Libraries>,
}

impl WithLibraries {
    /// Puts the libraries beside these files.
    pub fn new(real: Arc<dyn Files>, libraries: Arc<Libraries>) -> Self {
        Self { real, libraries }
    }

    /// `None` for a path of the workspace.
    async fn library(
        &self,
        path: &WorkspacePath,
        cancel: &CancellationToken,
    ) -> Result<Option<Found>, FileError> {
        let Some(path) = path.as_str().strip_prefix(LIBRARY) else {
            return Ok(None);
        };
        let (libraries, path, cancel) = (self.libraries.clone(), path.to_owned(), cancel.clone());
        on_its_own_thread(move || libraries.find(&path, &cancel))
            .await
            .map(Some)
    }
}

impl Found {
    /// The path as the model has to write it.
    fn named(&self, path: &WorkspacePath) -> WorkspacePath {
        let whole = WorkspacePath::new(format!("{LIBRARY}{}/{}", self.name, path.as_str()));
        whole.unwrap_or_else(|_| path.clone())
    }
}

#[async_trait]
impl Files for WithLibraries {
    async fn read(&self, path: &WorkspacePath) -> Result<FileContent, FileError> {
        match self.library(path, &CancellationToken::new()).await? {
            Some(found) => found.files.read(&found.inside).await,
            None => self.real.read(path).await,
        }
    }

    async fn change(
        &self,
        changes: &[FileChange],
        scope: &RunScope,
    ) -> Result<Vec<Fact>, ChangeRefused> {
        let paths = changes.iter().map(FileChange::path);
        let of_library = paths.filter(|path| path.as_str().starts_with(LIBRARY));
        let refused = |path: &WorkspacePath| {
            let why = "The source of a library can only be read. Change how the project uses it.";
            (path.clone(), FileError::Library(why.into()))
        };
        let problems: Vec<_> = of_library.map(refused).collect();
        if problems.is_empty() {
            self.real.change(changes, scope).await
        } else {
            Err(ChangeRefused { problems })
        }
    }

    async fn list(&self, query: &ListQuery, scope: &RunScope) -> Result<Listing, FileError> {
        let Some(found) = self.library(&query.folder, &scope.cancel).await? else {
            return self.real.list(query, scope).await;
        };
        let inside = ListQuery {
            folder: found.inside.clone(),
            ..query.clone()
        };
        let mut listing = found.files.list(&inside, scope).await?;
        for entry in &mut listing.entries {
            entry.path = found.named(&entry.path);
        }
        Ok(listing)
    }

    async fn search(
        &self,
        query: &SearchQuery,
        scope: &RunScope,
    ) -> Result<SearchResult, FileError> {
        let Some(found) = self.library(&query.folder, &scope.cancel).await? else {
            return self.real.search(query, scope).await;
        };
        let inside = SearchQuery {
            folder: found.inside.clone(),
            ..query.clone()
        };
        let mut result = found.files.search(&inside, scope).await?;
        for hit in &mut result.hits {
            hit.path = found.named(&hit.path);
        }
        Ok(result)
    }
}
