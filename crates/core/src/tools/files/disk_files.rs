//! The real files.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio_util::sync::CancellationToken;

use super::{
    change_all::{change_all, check},
    file_source::{find_in, FileSource},
    walk::{walk, Owner, Selection},
    ChangeRefused, FileChange, FileError, ListEntry, SearchQuery, SearchResult,
};
use crate::protocol::{Fact, WorkspacePath};

/// The files on disk. An app makes one for each workspace and all its runs share it, so that their changes take turns.
///
/// Known weakness: a program that does not use this, such as an editor, does not take turns. What it saves in the
/// same moment can be lost.
#[derive(Clone)]
pub struct DiskFiles {
    workspace: PathBuf,
    owner: Owner,
    changing: Arc<Mutex<()>>,
}

impl DiskFiles {
    /// Fails when the folder does not exist.
    pub fn new(workspace: &Path) -> Result<Self, FileError> {
        Ok(Self {
            workspace: workspace.canonicalize().map_err(file_error)?,
            owner: Owner::Project,
            changing: Arc::default(),
        })
    }

    /// The source of a library. Nobody changes it.
    pub(super) fn of_library(folder: &Path) -> Result<Self, FileError> {
        Ok(Self {
            owner: Owner::Library,
            ..Self::new(folder)?
        })
    }

    /// All files and folders that tools see too, for the app to show. It waits for the disk.
    pub fn all(&self, cancel: &CancellationToken) -> Result<BTreeSet<ListEntry>, FileError> {
        self.entries(
            &Selection::new(&WorkspacePath::default(), None, &[])?,
            cancel,
        )
    }

    /// The same search as that of the tools, for the app. It waits for the disk.
    pub fn find(
        &self,
        query: &SearchQuery,
        cancel: &CancellationToken,
    ) -> Result<SearchResult, FileError> {
        find_in(self, query, cancel)
    }

    /// The full path of the workspace.
    pub(super) fn folder(&self) -> &Path {
        &self.workspace
    }

    /// Waits until no other run changes files.
    pub(super) fn turn(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The full path. Refuses one that leads outside through a link.
    pub(super) fn inside(&self, path: &WorkspacePath) -> Result<PathBuf, FileError> {
        let full = self.workspace.join(path.as_str());
        let mut missing = Vec::new();
        for folder in full.ancestors() {
            if let Ok(mut real) = folder.canonicalize() {
                real.extend(missing.iter().rev());
                let is_inside = real.starts_with(&self.workspace);
                return is_inside.then_some(real).ok_or(FileError::Outside);
            }
            missing.extend(folder.file_name());
        }
        Err(FileError::NotFound)
    }

    /// Refuses what belongs to Git, also through a link. A hook or a setting in there runs programs, and no tool that
    /// asks the user would see it. Git's own commands change it.
    pub(super) fn may_change(&self, path: &WorkspacePath) -> Result<(), FileError> {
        let file = self.inside(path)?;
        let below = file.strip_prefix(&self.workspace).unwrap_or(&file);
        if below.iter().any(|name| name.eq_ignore_ascii_case(".git")) {
            return Err(FileError::BelongsToGit);
        }
        Ok(())
    }
}

impl FileSource for DiskFiles {
    fn text(&self, path: &WorkspacePath, largest: u64) -> Result<String, FileError> {
        let file = self.inside(path)?;
        let about = fs::metadata(&file).map_err(file_error)?;
        if about.is_dir() {
            return Err(FileError::Unavailable("it is a folder".into()));
        }
        if about.len() > largest {
            return Err(FileError::TooLarge);
        }
        let text = String::from_utf8(fs::read(&file).map_err(file_error)?);
        text.ok()
            .filter(|text| !text.contains('\0'))
            .ok_or(FileError::NotText)
    }

    fn entries(
        &self,
        selection: &Selection,
        cancel: &CancellationToken,
    ) -> Result<BTreeSet<ListEntry>, FileError> {
        let start = self.inside(&selection.folder)?;
        fs::metadata(&start).map_err(file_error)?;
        walk((&self.workspace, self.owner), &start, selection, cancel)
    }

    fn change_all(&self, changes: &[FileChange]) -> Result<Vec<Fact>, ChangeRefused> {
        let _turn = self.turn();
        let before = check(changes, self, self)?;
        change_all(changes, before, self)
    }
}

/// What a problem of the disk means for a tool.
pub(super) fn file_error(error: io::Error) -> FileError {
    if error.kind() == io::ErrorKind::NotFound {
        FileError::NotFound
    } else {
        FileError::Unavailable(error.to_string())
    }
}

/// What a file holds. `None` when it does not exist.
pub(super) fn content(file: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(file) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
