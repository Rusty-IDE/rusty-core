//! What Git leaves out of a repository: files that a `.gitignore` names, and other repositories inside of it.
//!
//! Without this, code that somebody generated or downloaded counts as code of the repository, and a repository in a folder of
//! another one is analysed twice.
//!
//! Known weaknesses: the ignore file of the user, which counts for all repositories, is not read, so that everybody gets the same
//! result. A file that is in Git although a `.gitignore` names it is left out.
use std::{ffi::OsStr, path::Path, sync::Arc};

use ignore::{gitignore::Gitignore, gitignore::GitignoreBuilder, Match};

use super::contained_fs::{read_contained_file, DirectoryEntry};

/// Longer ones are not written by people.
const LONGEST: u64 = 1024 * 1024;

/// The rules that count in one directory: its own, and then those of the directories around it.
#[derive(Clone, Default)]
pub(super) struct Rules(Option<Arc<Level>>);

struct Level {
    rules: Gitignore,
    around: Rules,
}

impl Rules {
    /// The rules of the whole repository that are not in a file of it.
    pub fn of_repository(root: &Path) -> Self {
        Self::default().with(root, Path::new(""), Path::new(".git/info/exclude"))
    }

    /// Adds those of a directory, when it has any.
    pub fn in_directory(self, root: &Path, directory: &Path, entries: &[DirectoryEntry]) -> Self {
        if !has(entries, ".gitignore") {
            return self;
        }
        self.with(root, directory, &directory.join(".gitignore"))
    }

    fn with(self, root: &Path, directory: &Path, file: &Path) -> Self {
        let Ok(text) = read_contained_file(root, file, LONGEST) else {
            return self;
        };
        let mut builder = GitignoreBuilder::new(root.join(directory));
        for line in String::from_utf8_lossy(&text).lines() {
            // Git also skips a line that it does not understand.
            builder.add_line(None, line).ok();
        }
        match builder.build() {
            Ok(rules) => Self(Some(Arc::new(Level {
                rules,
                around: self,
            }))),
            Err(_) => self,
        }
    }

    /// The nearest rule that fits decides, as in Git.
    pub fn leave_out(&self, path: &Path, is_directory: bool) -> bool {
        let mut level = self.0.as_deref();
        while let Some(here) = level {
            match here.rules.matched(path, is_directory) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => level = here.around.0.as_deref(),
            }
        }
        false
    }
}

/// Whether a directory with these entries is a repository of its own: a clone, a submodule or a worktree.
pub(super) fn is_repository(entries: &[DirectoryEntry]) -> bool {
    has(entries, ".git")
}

fn has(entries: &[DirectoryEntry], name: &str) -> bool {
    entries.iter().any(|entry| entry.name == OsStr::new(name))
}
