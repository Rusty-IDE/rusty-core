//! Finds the files of the workspace, without those nobody wants to see.

use std::{
    collections::BTreeSet,
    fs::read_dir,
    path::{Path, PathBuf},
};

use ignore::{
    overrides::{Override, OverrideBuilder},
    DirEntry, WalkBuilder,
};
use tokio_util::sync::CancellationToken;

use super::{EntryKind, FileError, ListEntry};
use crate::protocol::WorkspacePath;

/// Folders with dependencies and build results. Skipped also when Git does not ignore them.
const SKIPPED: &[&str] = &["__pycache__", "dist", "node_modules", "target", "venv"];

/// The same in the source of a library. What it was built into is often all there is, so `dist` counts.
const SKIPPED_IN_LIBRARY: &[&str] = &["__pycache__", "node_modules"];

/// How deep repositories inside the workspace are looked for.
const REPOSITORY_LEVELS: usize = 8;

/// Whose files they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    /// The project. What Git ignores there is not shown.
    Project,
    /// A library. What the project ignores says nothing about it.
    Library,
}

/// Which files and folders are wanted.
pub struct Selection {
    /// Where to look. It can also be one file.
    pub(super) folder: WorkspacePath,
    levels: usize,
    only: Override,
}

impl Selection {
    /// `levels` counts from the folder, and `None` means all. A pattern counts from the folder too.
    pub(super) fn new(
        folder: &WorkspacePath,
        levels: Option<usize>,
        only: &[String],
    ) -> Result<Self, FileError> {
        let bad = |error: ignore::Error| FileError::BadPattern(error.to_string());
        let mut patterns = OverrideBuilder::new("");
        for pattern in only {
            patterns.add(pattern).map_err(bad)?;
        }
        Ok(Self {
            folder: folder.clone(),
            levels: levels.unwrap_or(usize::MAX),
            only: patterns.build().map_err(bad)?,
        })
    }

    /// Whether this file or folder is wanted. The selected folder itself is not.
    pub(super) fn takes(&self, entry: &ListEntry) -> bool {
        let is_file = entry.kind == EntryKind::File;
        if entry.path == self.folder {
            return is_file;
        }
        let path = Path::new(entry.path.as_str());
        let below = match self.folder.as_str() {
            "." => Ok(path),
            folder => path.strip_prefix(folder),
        };
        below.is_ok_and(|below| {
            let is_wanted =
                self.only.is_empty() || (is_file && self.only.matched(below, false).is_whitelist());
            is_wanted && below.components().count() <= self.levels
        })
    }
}

/// Everything that is selected in this workspace. `start` is the full path of the selected folder or file.
pub(super) fn walk(
    (workspace, owner): (&Path, Owner),
    start: &Path,
    selection: &Selection,
    cancel: &CancellationToken,
) -> Result<BTreeSet<ListEntry>, FileError> {
    let mut entries = BTreeSet::new();
    for found in walker(start, owner, selection.levels).flatten() {
        if cancel.is_cancelled() {
            return Err(FileError::Cancelled);
        }
        let Some(kind) = found.file_type().filter(|kind| !kind.is_symlink()) else {
            continue;
        };
        let kind = if kind.is_dir() {
            EntryKind::Folder
        } else {
            EntryKind::File
        };
        let path = found.path().strip_prefix(workspace);
        let entry = path.ok().and_then(|path| entry(path, kind));
        entries.extend(entry.filter(|entry| selection.takes(entry)));
    }
    Ok(entries)
}

/// An entry of the workspace. `None` for a path that is not text.
pub(super) fn entry(path: &Path, kind: EntryKind) -> Option<ListEntry> {
    let path = WorkspacePath::new(path.to_str()?).ok()?;
    Some(ListEntry { path, kind })
}

/// Walks each repository from its own folder. The workspace may ignore the repositories in it, and their files are
/// still wanted.
fn walker(start: &Path, owner: Owner, levels: usize) -> ignore::Walk {
    if owner == Owner::Library {
        return WalkBuilder::new(start)
            .standard_filters(false)
            .max_depth(Some(levels))
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                entry.depth() == 0
                    || !(SKIPPED_IN_LIBRARY.contains(&name.as_ref()) || name.starts_with('.'))
            })
            .build();
    }
    let repositories = nested_repositories(start, levels.min(REPOSITORY_LEVELS));
    let mut builder = WalkBuilder::new(start);
    for repository in &repositories {
        builder.add(repository);
    }
    builder
        .hidden(false)
        .max_depth(Some(levels))
        .filter_entry(|entry| entry.depth() == 0 || !is_skipped(entry))
        .build()
}

fn is_skipped(entry: &DirEntry) -> bool {
    entry.file_type().is_some_and(|kind| kind.is_dir()) && is_skipped_folder(entry.path())
}

fn is_skipped_folder(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    SKIPPED.contains(&name.as_ref()) || (name.starts_with('.') && name != ".github")
}

fn nested_repositories(folder: &Path, levels: usize) -> Vec<PathBuf> {
    let mut repositories = Vec::new();
    if levels == 0 {
        return repositories;
    }
    let entries = read_dir(folder).into_iter().flatten().flatten();
    // A link is not a folder here, so it is not followed.
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    for inner in folders.map(|entry| entry.path()) {
        if is_skipped_folder(&inner) {
            continue;
        }
        repositories.extend(nested_repositories(&inner, levels - 1));
        if inner.join(".git").exists() {
            repositories.push(inner);
        }
    }
    repositories
}
