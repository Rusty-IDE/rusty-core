//! The files of the workspace, as tools see them.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::protocol::{Fact, FileVersion, RunScope, WorkspacePath};

/// Reads and changes files of the workspace.
///
/// Every implementation must:
/// - refuse a path that leads outside through a link, and any change inside a `.git` folder;
/// - make all changes of one `change` call or none: check every one first, and put files back when a later
///   one fails;
/// - leave each file complete, old or new, even after a crash.
///
/// A crash in the middle of several files can still leave some changed and others not. The disk offers no
/// way to change several files at once.
///
/// Implementations: `DiskFiles` and `VirtualFiles`, `AskingFiles` in front of the first, and `WithLibraries` in front of all.
#[async_trait]
pub trait Files: Send + Sync {
    /// Reads a text file.
    async fn read(&self, path: &WorkspacePath) -> Result<FileContent, FileError>;

    /// Makes all of these changes, or none, and reports each as a fact. May ask the user first.
    async fn change(
        &self,
        changes: &[FileChange],
        scope: &RunScope,
    ) -> Result<Vec<Fact>, ChangeRefused>;

    /// The files and folders in a folder, by name. Skips what [`search`](Files::search) skips.
    async fn list(&self, query: &ListQuery, scope: &RunScope) -> Result<Listing, FileError>;

    /// Finds lines. In virtual mode it sees the changes made so far, as `read` does.
    ///
    /// Skips what each repository in the workspace ignores, dependency and build folders, hidden folders except
    /// `.github`, files that are large or not text, and links.
    async fn search(
        &self,
        query: &SearchQuery,
        scope: &RunScope,
    ) -> Result<SearchResult, FileError>;
}

/// Which files and folders to list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListQuery {
    /// The folder to look in.
    pub folder: WorkspacePath,
    /// How many levels below it to show. 1 shows only what is directly in it.
    pub levels: usize,
    /// Only files that match one of these patterns, such as `*.rs` or `src/**/*.ts`. Empty means files and folders.
    pub only: Vec<String>,
    /// The most entries to return.
    pub limit: usize,
}

/// What is in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The files and folders, sorted by path.
    pub entries: Vec<ListEntry>,
    /// How many more there are.
    pub left_out: usize,
}

/// A file or a folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ListEntry {
    /// Where it is.
    pub path: WorkspacePath,
    /// What it is.
    pub kind: EntryKind,
}

/// Whether something in a folder is a file or a folder too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryKind {
    /// A file.
    File,
    /// A folder.
    Folder,
}

/// What to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    /// What a line must hold.
    pub find: SearchFor,
    /// The folder or the one file to look in.
    pub folder: WorkspacePath,
    /// Only files that match one of these patterns, such as `*.rs`. Empty means all.
    pub only: Vec<String>,
    /// The most lines to return.
    pub limit: usize,
}

/// What a line must hold. Upper and lower case count as the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchFor {
    /// This text.
    Text(String),
    /// Something that matches this regular expression.
    Pattern(String),
}

/// What a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    /// The lines, sorted by file and line.
    pub hits: Vec<SearchHit>,
    /// How many more there are, so that a full list is never taken for everything.
    pub left_out: usize,
}

/// A line that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// The file.
    pub path: WorkspacePath,
    /// The line, counted from 1.
    pub line: u32,
    /// Its text. Only the part around the find when the line is very long.
    pub text: String,
}

/// What a file held when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileContent {
    /// Its text.
    pub text: String,
    /// Identifies this content.
    pub version: FileVersion,
}

impl FileContent {
    /// Works out the version of a text.
    pub fn new(text: String) -> Self {
        let version = version_of(text.as_bytes());
        Self { text, version }
    }
}

/// Identifies this content.
pub(super) fn version_of(content: &[u8]) -> FileVersion {
    FileVersion(format!("{:x}", Sha256::digest(content)))
}

/// One change of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileChange {
    /// Create or replace it.
    Write {
        /// The file.
        path: WorkspacePath,
        /// Its new text.
        text: String,
        /// What it must be now.
        expected: Expected,
    },
    /// Delete it.
    Delete {
        /// The file.
        path: WorkspacePath,
        /// The content it must have now.
        expected: FileVersion,
    },
}

impl FileChange {
    /// The file it is about.
    pub fn path(&self) -> &WorkspacePath {
        match self {
            Self::Write { path, .. } | Self::Delete { path, .. } => path,
        }
    }

    /// What the file must be now.
    pub fn expected(&self) -> Expected {
        match self {
            Self::Write { expected, .. } => expected.clone(),
            Self::Delete { expected, .. } => Expected::Version(expected.clone()),
        }
    }
}

/// Nothing was changed, because at least one change is not possible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("no file was changed: {problems:?}")]
pub struct ChangeRefused {
    /// Every file with a problem, not only the first.
    pub problems: Vec<(WorkspacePath, FileError)>,
}

/// What must be true before a file is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expected {
    /// It does not exist yet.
    Missing,
    /// It still has the content that was read.
    Version(FileVersion),
}

/// A file could not be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// It does not exist.
    #[error("the file does not exist")]
    NotFound,
    /// It changed since it was read, or exists when it should not.
    #[error("the file is not in the expected state")]
    OutOfDate,
    /// It leads outside the workspace.
    #[error("the path leads outside the workspace")]
    Outside,
    /// It belongs to Git, which can run programs from there.
    #[error("the folder .git cannot be changed")]
    BelongsToGit,
    /// The user did not agree. Says to what, and why not when there was a reason.
    #[error("the user did not allow it: {0}")]
    NotAllowed(String),
    /// It is not text.
    #[error("the file is not text")]
    NotText,
    /// It is larger than a tool may read.
    #[error("the file is too large")]
    TooLarge,
    /// The search or file pattern is not valid.
    #[error("the pattern is not valid: {0}")]
    BadPattern(String),
    /// Something about the source of a library. Says what to do.
    #[error("{0}")]
    Library(String),
    /// The run was cancelled.
    #[error("cancelled")]
    Cancelled,
    /// The disk refused.
    #[error("the file cannot be used: {0}")]
    Unavailable(String),
}
