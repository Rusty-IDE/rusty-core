//! Finds what commands changed, by comparing the workspace with a copy of it.

use std::{collections::BTreeSet, fs, io, path::Path, time::SystemTime};

use tokio_util::sync::CancellationToken;

use super::{
    attempt::{Attempt, State},
    kept_files::{remove, stamp, version},
    log::{ChangedBy, Line, Record},
};
use crate::{
    protocol::{FileVersion, WorkspacePath},
    tools::files::{file_source::FileSource, walk::Selection, EntryKind, FileError},
};

/// The largest workspace that is copied, in bytes and in files. The first copy of 1,800 files takes
/// half a second where a copy takes no room, and longer elsewhere. Every later command takes a tenth of a second more.
const LARGEST: u64 = 1024 * 1024 * 1024;
const MOST_FILES: usize = 20_000;

/// Writes down what commands changed since the last look, and brings the copy up to date. The first look only copies.
///
/// A file that changed while no command ran was changed by a tool, which said so, or by someone else. When something
/// cannot be looked at, the work goes on, and the user is told that changes may be missing.
pub(super) fn take_stock(attempt: &Attempt, state: &mut State) {
    if look(attempt, state).is_err() {
        state.write_or_miss(vec![Line::Missed]);
    }
}

fn look(attempt: &Attempt, state: &mut State) -> Result<(), LookFailed> {
    let last_look = attempt.kept.last_look();
    attempt.kept.begin_look()?;
    let changed = changed_files(attempt)?;
    let before = Before {
        last_look,
        gone: gone(attempt, &changed),
    };
    let mut lines = Vec::new();
    let mut missed = false;
    for path in &changed {
        let record = if state.log.command_ran {
            by_command(attempt, state, path, &before)
        } else {
            by_others(attempt, state, path)
        };
        match record {
            Ok(record) => {
                lines.extend(record.map(|record| Line::File(path.clone(), Some(record))));
            }
            Err(_) => missed = true,
        }
    }
    // First the log and then the copy, because the originals come from the copy.
    state.log.write(lines)?;
    for path in &changed {
        missed |= update_copy(attempt, path).is_err();
    }
    if missed {
        state.log.write(vec![Line::Missed])?;
    }
    attempt.kept.end_look()?;
    if state.log.command_ran && state.running == 0 {
        state.log.write(vec![Line::CommandRan(false)])?;
    }
    Ok(())
}

/// The files that are not as in the copy. A file that Git ignores now but not before is still looked at.
fn changed_files(attempt: &Attempt) -> Result<BTreeSet<WorkspacePath>, LookFailed> {
    let everything = Selection::new(&WorkspacePath::default(), None, &[])?;
    let entries = attempt
        .disk
        .entries(&everything, &CancellationToken::new())?;
    let files = entries
        .into_iter()
        .filter(|entry| entry.kind == EntryKind::File);
    let mut files: BTreeSet<_> = files.map(|file| file.path).collect();
    let workspace = attempt.disk.folder();
    let sizes = files
        .iter()
        .filter_map(|path| stamp(&workspace.join(path.as_str())));
    if files.len() > MOST_FILES || sizes.map(|(size, _)| size).sum::<u64>() > LARGEST {
        return Err(LookFailed);
    }
    files.extend(attempt.kept.copied());
    let is_changed = |path: &WorkspacePath| {
        stamp(&workspace.join(path.as_str())) != stamp(&attempt.kept.copy(path))
    };
    files.retain(is_changed);
    Ok(files)
}

/// What is known from before a command.
struct Before {
    last_look: Option<SystemTime>,
    /// The content of files that are gone. A file that appears with one of these was moved, and keeps its old date.
    gone: Vec<FileVersion>,
}

fn gone(attempt: &Attempt, changed: &BTreeSet<WorkspacePath>) -> Vec<FileVersion> {
    let workspace = attempt.disk.folder();
    let gone = changed
        .iter()
        .filter(|path| !workspace.join(path.as_str()).exists());
    gone.filter_map(|path| version(&attempt.kept.copy(path)).ok()?)
        .collect()
}

fn by_command(
    attempt: &Attempt,
    state: &State,
    path: &WorkspacePath,
    before: &Before,
) -> io::Result<Option<Record>> {
    let file = attempt.disk.folder().join(path.as_str());
    let left = version(&file)?;
    if let Some(known) = state.log.records.get(path) {
        let is_new = known.left != left;
        return Ok(is_new.then(|| Record {
            left,
            by: ChangedBy::Command,
            ..known.clone()
        }));
    }
    let copy = attempt.kept.copy(path);
    let old = version(&copy)?;
    let is_real = match (&old, &left) {
        (Some(_), _) => old != left,
        // A file can also appear because Git does not ignore it any more. Undoing must not delete that one.
        (None, Some(new)) => before.gone.contains(new) || is_newer(&file, before.last_look),
        (None, None) => false,
    };
    if !is_real {
        return Ok(None);
    }
    if old.is_some() {
        attempt.kept.keep(&copy, &attempt.kept.original(path))?;
    }
    Ok(Some(Record {
        existed: old.is_some(),
        left,
        by: ChangedBy::Command,
        also_by_others: false,
    }))
}

/// Only files the attempt changed as well matter.
fn by_others(attempt: &Attempt, state: &State, path: &WorkspacePath) -> io::Result<Option<Record>> {
    let Some(known) = state.log.records.get(path) else {
        return Ok(None);
    };
    let now = version(&attempt.disk.folder().join(path.as_str()))?;
    Ok((known.left != now).then(|| Record {
        also_by_others: true,
        ..known.clone()
    }))
}

fn is_newer(file: &Path, moment: Option<SystemTime>) -> bool {
    let created = fs::metadata(file).and_then(|about| about.created());
    matches!((created, moment), (Ok(created), Some(moment)) if created >= moment)
}

fn update_copy(attempt: &Attempt, path: &WorkspacePath) -> io::Result<()> {
    let file = attempt.disk.folder().join(path.as_str());
    let copy = attempt.kept.copy(path);
    if stamp(&file).is_some() {
        attempt.kept.keep(&file, &copy)
    } else {
        remove(&copy)
    }
}

/// The workspace could not be looked at, or is too large for it.
struct LookFailed;

impl From<io::Error> for LookFailed {
    fn from(_: io::Error) -> Self {
        Self
    }
}

impl From<FileError> for LookFailed {
    fn from(_: FileError) -> Self {
        Self
    }
}
