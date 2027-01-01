//! What one attempt changed.

use std::{
    io,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::{
    kept_files::{version, KeptFiles},
    log::{ChangedBy, Line, Log, Record},
    stock::take_stock,
};
use crate::{
    protocol::WorkspacePath,
    tools::files::{
        disk_files::file_error, file_source::on_its_own_thread, interface::version_of,
        ChangeRefused, DiskFiles, Expected, FileChange, FileError,
    },
};

/// Remembers what an attempt changed, and can put it back. [`ChatChanges`](crate::tools::ChatChanges) keeps one open for a
/// chat until its work is kept or undone. Clones are the same attempt, and sub-agents use the one of their parent.
#[derive(Clone)]
pub struct Attempt {
    pub(super) disk: DiskFiles,
    pub(super) kept: KeptFiles,
    state: Arc<Mutex<State>>,
    /// Held from writing a change down until it is made, and while the workspace is looked at. Otherwise a look in
    /// between would take the change for one of somebody else.
    pub(super) changing: Arc<tokio::sync::Mutex<()>>,
}

pub(super) struct State {
    pub log: Log,
    /// How many commands run now.
    pub running: usize,
}

/// What was known about files before a change.
pub(super) type Earlier = Vec<(WorkspacePath, Option<Record>)>;

impl Attempt {
    /// Begins an attempt, or goes on with the one in this folder. The folder must be hidden, ignored by Git, and best on
    /// the same disk as the workspace.
    pub fn open(folder: &Path, workspace: DiskFiles) -> Result<Self, FileError> {
        let kept = KeptFiles::new(folder).map_err(file_error)?;
        let log = Log::open(&kept.log()).map_err(file_error)?;
        Ok(Self {
            disk: workspace,
            kept,
            state: Arc::new(Mutex::new(State { log, running: 0 })),
            changing: Arc::default(),
        })
    }

    /// Whether nothing was changed yet, as far as the log says. A command that ran may have changed something.
    pub fn is_untouched(&self) -> bool {
        let log = &self.state().log;
        log.records.is_empty() && !log.command_ran && !log.missed
    }

    /// Whether the user talked about finished work, or kept a part of it already. Then it is not one piece with the chat any more.
    pub fn was_reviewed(&self) -> bool {
        let log = &self.state().log;
        log.finished && (log.base.is_some() || !log.kept.is_empty())
    }

    /// The files of which the user kept something already.
    pub fn kept_before(&self) -> Vec<WorkspacePath> {
        self.state().log.kept.iter().cloned().collect()
    }

    /// Whether the work is done. The next run goes on with it until the user has decided.
    pub fn is_finished(&self) -> bool {
        self.state().log.finished
    }

    /// Notes that the work is done. Nothing is looked at any more, so what others change from now on is not taken for work of
    /// the attempt. The copy of the workspace goes, because every finished chat would hold one.
    ///
    /// Returns whether there is anything to undo.
    pub fn finish(&self) -> Result<bool, FileError> {
        let mut state = self.state();
        if state.log.command_ran {
            take_stock(self, &mut state);
        }
        state.log.write(vec![Line::Finished]).map_err(file_error)?;
        self.kept.remove_copy().map_err(file_error)?;
        Ok(!state.log.records.is_empty() || state.log.missed)
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps the originals of files a tool will change, and writes down what it will leave. Returns what was known
    /// before, for a change that fails.
    pub(super) fn before_change(&self, changes: &[FileChange]) -> Result<Earlier, ChangeRefused> {
        let mut state = self.state();
        let mut earlier = Vec::new();
        let mut lines = Vec::new();
        for change in changes {
            let path = change.path();
            let known = state.log.records.get(path);
            let record = self.record(change, known).map_err(|e| not_kept(path, &e))?;
            if let Some(record) = record {
                earlier.push((path.clone(), known.cloned()));
                lines.push(Line::File(path.clone(), Some(record)));
            }
        }
        let written = state.log.write(lines);
        if let (Err(error), Some(change)) = (written, changes.first()) {
            return Err(not_kept(change.path(), &error));
        }
        Ok(earlier)
    }

    /// `None` when the file is not as expected. The change is refused then.
    fn record(&self, change: &FileChange, known: Option<&Record>) -> io::Result<Option<Record>> {
        let path = change.path();
        let Ok(file) = self.disk.inside(path) else {
            return Ok(None);
        };
        let expected = match change.expected() {
            Expected::Missing => None,
            Expected::Version(version) => Some(version),
        };
        let mut look_at = file;
        if known.is_none() && expected.is_some() && look_at.exists() {
            // Looks at what was kept, so that it is the original also when the file changes in this moment.
            self.kept.keep(&look_at, &self.kept.original(path))?;
            look_at = self.kept.original(path);
        }
        if version(&look_at)? != expected {
            return Ok(None);
        }
        let left = match change {
            FileChange::Write { text, .. } => Some(version_of(text.as_bytes())),
            FileChange::Delete { .. } => None,
        };
        Ok(Some(Record {
            left,
            existed: known.map_or(expected.is_some(), |known| known.existed),
            by: known.map_or(ChangedBy::Tool, |known| known.by),
            also_by_others: known
                .is_some_and(|known| known.also_by_others || known.left != expected),
        }))
    }

    /// Goes back to what was known before a change that failed.
    pub(super) fn change_failed(&self, earlier: Earlier) -> io::Result<()> {
        let lines = earlier.into_iter();
        let lines = lines.map(|(path, known)| Line::File(path, known));
        self.state().log.write(lines.collect())
    }

    /// Looks at the workspace before a command starts. The command counts as running until the result is dropped, also
    /// when nobody waits for it any more.
    pub(super) async fn command_starts(&self) -> RunningCommand {
        let _turn = self.changing.lock().await;
        let attempt = self.clone();
        on_its_own_thread(move || {
            let mut state = attempt.state();
            take_stock(&attempt, &mut state);
            state.running += 1;
            // Without this line, a crash during the command would make its changes look like those of the user.
            state.write_or_miss(vec![Line::CommandRan(true)]);
            drop(state);
            RunningCommand(attempt)
        })
        .await
    }

    /// Finds what commands have changed until now.
    pub(super) async fn look(&self) {
        let _turn = self.changing.lock().await;
        let attempt = self.clone();
        on_its_own_thread(move || take_stock(&attempt, &mut attempt.state())).await;
    }
}

impl State {
    /// Writes lines down. When that is not possible the work goes on, and the user is told that something is missing.
    pub fn write_or_miss(&mut self, lines: Vec<Line>) {
        if self.log.write(lines).is_err() {
            self.log.missed = true;
        }
    }
}

/// A command that runs now.
pub(super) struct RunningCommand(Attempt);

impl Drop for RunningCommand {
    fn drop(&mut self) {
        self.0.state().running -= 1;
    }
}

fn not_kept(path: &WorkspacePath, error: &io::Error) -> ChangeRefused {
    let text = format!("its original could not be kept: {error}");
    ChangeRefused {
        problems: vec![(path.clone(), FileError::Unavailable(text))],
    }
}
