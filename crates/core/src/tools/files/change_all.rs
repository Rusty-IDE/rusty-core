//! Changes several files, or none of them.

use std::collections::BTreeSet;

use super::{
    choice::refused,
    file_source::FileSource,
    swap::{swap_all, Swap},
    ChangeRefused, DiskFiles, Expected, FileChange, FileContent, FileError,
};
use crate::protocol::{Fact, WorkspacePath};

/// What each file holds before the change. `None` when it does not exist.
pub(super) type Before = Vec<Option<String>>;

type Problem = (WorkspacePath, FileError);

/// Whether every file may be changed and is as expected. Reports every problem and not only the first.
pub(super) fn check(
    changes: &[FileChange],
    files: &impl FileSource,
    disk: &DiskFiles,
) -> Result<Before, ChangeRefused> {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    let mut before = Vec::new();
    for change in changes {
        let is_repeated = !seen.insert(change.path());
        let state = if is_repeated {
            Err(FileError::Unavailable(
                "it is changed twice in one call".into(),
            ))
        } else {
            let now = files.text(change.path(), u64::MAX);
            let state = as_expected(now, &change.expected());
            disk.may_change(change.path()).and(state)
        };
        match state {
            Ok(text) => before.push(text),
            Err(error) => problems.push((change.path().clone(), error)),
        }
    }
    refuse_if_any(problems).map(|()| before)
}

fn as_expected(
    now: Result<String, FileError>,
    expected: &Expected,
) -> Result<Option<String>, FileError> {
    match (now, expected) {
        (Err(FileError::NotFound), Expected::Missing) => Ok(None),
        (Ok(text), Expected::Version(version)) => {
            let now = FileContent::new(text);
            (now.version == *version)
                .then_some(Some(now.text))
                .ok_or(FileError::OutOfDate)
        }
        (Ok(_), Expected::Missing) => Err(FileError::OutOfDate),
        (Err(error), _) => Err(error),
    }
}

/// Makes changes that were checked.
pub(super) fn change_all(
    changes: &[FileChange],
    before: Before,
    files: &DiskFiles,
) -> Result<Vec<Fact>, ChangeRefused> {
    let mut swaps = Vec::new();
    for (change, before) in changes.iter().zip(before) {
        let path = change.path();
        let file = files.inside(path).map_err(|error| refused(path, error))?;
        let before = before.map(String::into_bytes);
        swaps.push(match change {
            FileChange::Write { text, .. } => {
                Swap::write(path, file.clone(), before, (text.as_bytes(), &file))?
            }
            FileChange::Delete { .. } => Swap::remove(path, file, before),
        });
    }
    swap_all(swaps)?;
    Ok(changes.iter().map(fact).collect())
}

/// What a change did.
pub(super) fn fact(change: &FileChange) -> Fact {
    match change {
        FileChange::Write { path, text, .. } => Fact::FileChanged {
            path: path.clone(),
            version: FileContent::new(text.clone()).version,
        },
        FileChange::Delete { path, .. } => Fact::FileDeleted { path: path.clone() },
    }
}

fn refuse_if_any(problems: Vec<Problem>) -> Result<(), ChangeRefused> {
    if problems.is_empty() {
        Ok(())
    } else {
        Err(ChangeRefused { problems })
    }
}
