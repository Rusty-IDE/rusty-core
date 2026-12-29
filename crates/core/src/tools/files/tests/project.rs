//! Short ways to use the files of a small project.

use tempfile::TempDir;

use crate::{
    protocol::WorkspacePath,
    test_support::{path, run_scope},
    tools::{
        DiskFiles, EntryKind, Expected, FileChange, FileContent, FileError, Files, ListQuery,
        SearchFor, SearchQuery, VirtualFiles,
    },
};

/// Virtual mode in this project, with the changes it saved earlier.
pub fn virtual_files(folder: &TempDir, disk: &DiskFiles) -> VirtualFiles {
    let saved_in = folder.path().join(".rusty/chats/virtual.json");
    VirtualFiles::open(&saved_in, disk.clone()).expect("the folder is ours")
}

pub fn write(name: &str, text: &str, expected: Expected) -> FileChange {
    FileChange::Write {
        path: path(name),
        text: text.into(),
        expected,
    }
}

pub fn delete(name: &str, text: &str) -> FileChange {
    FileChange::Delete {
        path: path(name),
        expected: FileContent::new(text.into()).version,
    }
}

/// Expects the file to hold this text.
pub fn holds(text: &str) -> Expected {
    Expected::Version(FileContent::new(text.into()).version)
}

pub async fn text_of(files: &impl Files, name: &str) -> Result<String, FileError> {
    files.read(&path(name)).await.map(|content| content.text)
}

/// The names in a folder. Folders end with `/`.
pub async fn names(files: &impl Files, folder: &str, levels: usize, only: &[&str]) -> Vec<String> {
    let query = ListQuery {
        folder: path(folder),
        levels,
        only: owned(only),
        limit: 100,
    };
    let listing = files
        .list(&query, &run_scope())
        .await
        .expect("the folder can be listed");
    let name = |path: &WorkspacePath, end| format!("{}{end}", path.as_str());
    let shown = listing.entries.iter().map(|entry| match entry.kind {
        EntryKind::File => name(&entry.path, ""),
        EntryKind::Folder => name(&entry.path, "/"),
    });
    shown.collect()
}

/// Where a text is found, as `file:line`.
pub async fn places(files: &impl Files, text: &str) -> Vec<String> {
    let find = SearchFor::Text(text.into());
    let found = files
        .search(&everywhere(find), &run_scope())
        .await
        .expect("the search works");
    let place = |path: &WorkspacePath, line| format!("{}:{line}", path.as_str());
    found
        .hits
        .iter()
        .map(|hit| place(&hit.path, hit.line))
        .collect()
}

pub fn everywhere(find: SearchFor) -> SearchQuery {
    SearchQuery {
        find,
        folder: path("."),
        only: Vec::new(),
        limit: 100,
    }
}

pub fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).into()).collect()
}
