//! What the user can decide about changes: which files changed, what each held before, and what to do with them.

use std::collections::BTreeMap;

use super::{
    swap::{swap_all, Swap},
    ChangeRefused, ChangedBy, FileError,
};
use crate::protocol::WorkspacePath;

/// Changes the user can still keep or undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// Every file that is not as it was before, sorted by path.
    pub files: Vec<ChangedFile>,
    /// Where the changes are.
    pub place: Place,
    /// Whether commands may have changed more than this, because the workspace is too large or could not be read.
    pub may_be_more: bool,
    /// Whether the run finished its work. Its changes count as kept then, and can be undone until the next message.
    pub run_finished: bool,
}

/// Where changes are until the user decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In the project. Undoing puts the files back.
    InTheProject,
    /// Saved beside the chat, as virtual mode does. Keeping writes them into the project.
    OnlyInTheChat,
}

/// A file that is not as it was before the work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    /// The file.
    pub path: WorkspacePath,
    /// Who changed it.
    pub by: ChangedBy,
    /// What happened to it afterwards.
    pub since: Since,
    /// What it held before. `None` when it did not exist. In virtual mode, what is on the disk now.
    pub before: Option<Vec<u8>>,
    /// What it holds with the change. `None` when it is deleted.
    pub after: Option<Vec<u8>>,
}

/// What happened to a file after it was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since {
    /// Nothing, so the choice is safe.
    Nothing,
    /// Someone else changed it too, such as the user in an editor. Keeping a virtual change, or undoing a real one, would
    /// lose that.
    ChangedByOthers,
}

/// What to do with one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Go on, also when that loses what someone else changed.
    Overwrite,
    /// Leave the file on the disk as it is.
    Leave,
}

/// What the user said about single files. The others follow the choice for all of them.
pub type Decisions = BTreeMap<WorkspacePath, Decision>;

/// What a choice did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    /// The files that were written, put back or deleted.
    pub done: Vec<WorkspacePath>,
    /// The files that were left as they are, because the user said so.
    pub left: Vec<WorkspacePath>,
}

/// Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChoiceError {
    /// The user has to decide about these files first.
    #[error("someone else changed some of the files too: {0:?}")]
    NotDecided(Vec<WorkspacePath>),
    /// A file cannot be changed.
    #[error(transparent)]
    Failed(#[from] ChangeRefused),
    /// What was kept about the changes cannot be read.
    #[error(transparent)]
    Unavailable(#[from] FileError),
}

/// Changes all of these files or none. `swap` makes one ready.
pub(super) fn settle(
    files: Vec<ChangedFile>,
    decisions: &Decisions,
    swap: impl Fn(ChangedFile) -> Result<Swap, ChangeRefused>,
) -> Result<Settled, ChoiceError> {
    let paths = |files: &[ChangedFile]| files.iter().map(|file| file.path.clone()).collect();
    let (left, files): (Vec<_>, Vec<_>) = files
        .into_iter()
        .partition(|file| decisions.get(&file.path) == Some(&Decision::Leave));
    let is_open = |file: &&ChangedFile| {
        file.since == Since::ChangedByOthers && !decisions.contains_key(&file.path)
    };
    let open: Vec<_> = files.iter().filter(is_open).cloned().collect();
    if !open.is_empty() {
        return Err(ChoiceError::NotDecided(paths(&open)));
    }
    let settled = Settled {
        done: paths(&files),
        left: paths(&left),
    };
    let swaps = files.into_iter().map(swap);
    swap_all(swaps.collect::<Result<_, _>>()?)?;
    Ok(settled)
}

/// One file is the reason why nothing was changed.
pub(super) fn refused(path: &WorkspacePath, error: FileError) -> ChangeRefused {
    ChangeRefused {
        problems: vec![(path.clone(), error)],
    }
}
