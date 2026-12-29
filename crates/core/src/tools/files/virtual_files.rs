//! Files in virtual mode: changes are kept beside the chat and the real files stay as they are.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio_util::sync::CancellationToken;

use super::{
    change_all::{check, fact},
    choice::{refused, settle, ChangedFile, ChoiceError, Decisions, Settled, Since},
    disk_files::{content, file_error},
    file_source::{on_its_own_thread, FileSource},
    interface::version_of,
    swap::{write_whole, Swap},
    walk::{entry, Selection},
    ChangeRefused, ChangedBy, DiskFiles, EntryKind, Expected, FileChange, FileError, ListEntry,
};
use crate::protocol::{Fact, WorkspacePath};

type Pending = BTreeMap<WorkspacePath, FileChange>;

/// The real files with the changes made so far on top. The real ones stay as they are until the user keeps the changes.
///
/// The changes are saved in one file with every call, so that they are still there after a crash and for the next run.
#[derive(Clone)]
pub struct VirtualFiles {
    real: DiskFiles,
    saved_in: Arc<Path>,
    pending: Arc<Mutex<Pending>>,
}

impl VirtualFiles {
    /// Goes on with the changes saved in this file, if there are any.
    pub fn open(saved_in: &Path, real: DiskFiles) -> Result<Self, FileError> {
        let saved = content(saved_in).map_err(file_error)?;
        let changes: Vec<FileChange> = match saved {
            Some(saved) => serde_json::from_slice(&saved)
                .map_err(|_| FileError::Unavailable("the saved changes are damaged".into()))?,
            None => Vec::new(),
        };
        let by_path = changes
            .into_iter()
            .map(|change| (change.path().clone(), change));
        Ok(Self {
            real,
            saved_in: saved_in.into(),
            pending: Arc::new(Mutex::new(by_path.collect())),
        })
    }

    /// Whether nothing waits for the user.
    pub fn is_empty(&self) -> bool {
        self.changes().is_empty()
    }

    /// Every file that would change, compared with the real one.
    pub async fn waiting(&self) -> Result<Vec<ChangedFile>, ChangeRefused> {
        let files = self.clone();
        on_its_own_thread(move || files.compare_all()).await
    }

    /// Writes all changes into the real files, or none. A file that someone changed in the meantime needs a decision. After
    /// a crash in the middle it can simply be asked again.
    pub async fn make_real(&self, decisions: &Decisions) -> Result<Settled, ChoiceError> {
        let (files, decisions) = (self.clone(), decisions.clone());
        on_its_own_thread(move || {
            let _turn = files.real.turn();
            settle(files.compare_all()?, &decisions, |file| files.swap(file))
        })
        .await
    }

    fn compare_all(&self) -> Result<Vec<ChangedFile>, ChangeRefused> {
        let mut changed = Vec::new();
        for change in self.changes().values() {
            let file = self.compare(change);
            changed.extend(file.map_err(|error| refused(change.path(), error))?);
        }
        Ok(changed)
    }

    /// `None` when the real file is like that already.
    fn compare(&self, change: &FileChange) -> Result<Option<ChangedFile>, FileError> {
        let path = change.path();
        self.real.may_change(path)?;
        let before = content(&self.real.inside(path)?).map_err(file_error)?;
        let after = match change {
            FileChange::Write { text, .. } => Some(text.clone().into_bytes()),
            FileChange::Delete { .. } => None,
        };
        if before == after {
            return Ok(None);
        }
        let now = before.as_deref().map(version_of);
        let is_as_expected = now.map_or(Expected::Missing, Expected::Version) == change.expected();
        Ok(Some(ChangedFile {
            path: path.clone(),
            by: ChangedBy::Tool,
            since: if is_as_expected {
                Since::Nothing
            } else {
                Since::ChangedByOthers
            },
            before,
            after,
        }))
    }

    fn swap(&self, changed: ChangedFile) -> Result<Swap, ChangeRefused> {
        let path = &changed.path;
        let file = self
            .real
            .inside(path)
            .map_err(|error| refused(path, error))?;
        match changed.after {
            Some(text) => Swap::write(path, file.clone(), changed.before, (&text, &file)),
            None => Ok(Swap::remove(path, file, changed.before)),
        }
    }

    fn save(&self, pending: &Pending) -> Result<(), FileError> {
        let changes: Vec<_> = pending.values().collect();
        let text = serde_json::to_vec(&changes)
            .map_err(|error| FileError::Unavailable(error.to_string()))?;
        write_whole(&self.saved_in, &text).map_err(file_error)
    }

    fn changes(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl FileSource for VirtualFiles {
    fn text(&self, path: &WorkspacePath, largest: u64) -> Result<String, FileError> {
        match self.changes().get(path) {
            Some(FileChange::Write { text, .. }) => Ok(text.clone()),
            Some(FileChange::Delete { .. }) => Err(FileError::NotFound),
            None => self.real.text(path, largest),
        }
    }

    fn entries(
        &self,
        selection: &Selection,
        cancel: &CancellationToken,
    ) -> Result<BTreeSet<ListEntry>, FileError> {
        let real = self.real.entries(selection, cancel);
        let mut entries = match &real {
            Err(FileError::NotFound) => BTreeSet::new(),
            Ok(_) | Err(_) => real.clone()?,
        };
        for change in self.changes().values() {
            match change {
                FileChange::Write { path, .. } => entries.extend(with_folders(path, selection)),
                FileChange::Delete { path, .. } => entries.retain(|entry| entry.path != *path),
            }
        }
        if entries.is_empty() {
            return real;
        }
        Ok(entries)
    }

    fn change_all(&self, changes: &[FileChange]) -> Result<Vec<Fact>, ChangeRefused> {
        let _turn = self.real.turn();
        check(changes, self, &self.real)?;
        let mut pending = self.changes();
        let mut next = pending.clone();
        for change in changes {
            let earlier = next.remove(change.path());
            if let Some(change) = on_top_of(earlier, change.clone()) {
                next.insert(change.path().clone(), change);
            }
        }
        self.save(&next).map_err(|error| ChangeRefused {
            problems: changes
                .iter()
                .map(|change| (change.path().clone(), error.clone()))
                .collect(),
        })?;
        *pending = next;
        Ok(changes.iter().map(fact).collect())
    }
}

/// Two changes of one file as one. It expects what the first one did. `None` when nothing is left to do.
fn on_top_of(earlier: Option<FileChange>, later: FileChange) -> Option<FileChange> {
    let first = earlier.map_or_else(|| later.expected(), |earlier| earlier.expected());
    match (later, first) {
        (FileChange::Write { path, text, .. }, expected) => Some(FileChange::Write {
            path,
            text,
            expected,
        }),
        (FileChange::Delete { path, .. }, Expected::Version(expected)) => {
            Some(FileChange::Delete { path, expected })
        }
        (FileChange::Delete { .. }, Expected::Missing) => None,
    }
}

/// A new file and the folders it is in, as far as they are selected.
fn with_folders(file: &WorkspacePath, selection: &Selection) -> Vec<ListEntry> {
    let folders = Path::new(file.as_str()).ancestors().skip(1);
    let mut entries: Vec<_> = folders
        .filter_map(|folder| entry(folder, EntryKind::Folder))
        .collect();
    entries.push(ListEntry {
        path: file.clone(),
        kind: EntryKind::File,
    });
    entries.retain(|entry| selection.takes(entry));
    entries
}
