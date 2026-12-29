//! A workspace with an attempt.

use std::{collections::BTreeMap, fs, sync::Arc};

use async_trait::async_trait;
use tempfile::TempDir;

use crate::{
    protocol::{Command, RunScope},
    test_support::{command, path, project, run_scope},
    tools::{
        Attempt, ChangedBy, ChoiceError, CommandEnd, CommandError, CommandResult, Commands,
        Decision, DiskFiles, Expected, FileChange, FileContent, Files, RecordingCommands,
        RecordingFiles, Settled, Since,
    },
};

pub struct Bench {
    pub folder: TempDir,
    pub disk: DiskFiles,
    pub attempt: Attempt,
}

/// A workspace with these files, and an attempt that begins.
pub fn bench(files: &[(&str, &str)]) -> Bench {
    let (folder, disk) = project(files);
    let kept = folder.path().join(".rusty/undo/chat");
    let attempt = Attempt::open(&kept, disk.clone()).expect("the folder is ours");
    Bench {
        folder,
        disk,
        attempt,
    }
}

impl Bench {
    /// Opens the attempt again, as after a crash.
    pub fn reopen(&mut self) {
        let kept = self.folder.path().join(".rusty/undo/chat");
        self.attempt = Attempt::open(&kept, self.disk.clone()).expect("the folder is ours");
    }

    pub fn files(&self) -> RecordingFiles {
        RecordingFiles::new(Arc::new(self.disk.clone()), self.attempt.clone())
    }

    /// Changes files as a tool would.
    pub async fn tool(&self, changes: &[FileChange]) {
        let changed = self.files().change(changes, &run_scope()).await;
        changed.expect("every file is as expected");
    }

    /// Runs a command that does this.
    pub async fn command(&self, work: impl Fn() + Send + Sync + 'static) {
        let commands = RecordingCommands::new(Arc::new(Does(work)), self.attempt.clone());
        let result = commands.run(command("work", &[]), &run_scope()).await;
        result.expect("it always works");
    }

    /// What a file holds, or `None` when it is gone.
    pub fn text(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.folder.path().join(name)).ok()
    }

    /// The files that would be put back.
    pub async fn changed(&self) -> Vec<(String, ChangedBy, Since)> {
        let changes = self.attempt.changes().await.expect("the files can be read");
        let files = changes.files.into_iter();
        files
            .map(|file| (file.path.as_str().into(), file.by, file.since))
            .collect()
    }

    pub async fn put_back(&self) -> Result<Settled, ChoiceError> {
        self.attempt.put_back(&BTreeMap::new()).await
    }

    pub async fn decide(&self, decided: &[(&str, Decision)]) -> Settled {
        let decided = decided.iter().map(|(name, what)| (path(name), *what));
        let done = self.attempt.put_back(&decided.collect()).await;
        done.expect("everything is decided")
    }
}

/// A command that calls a function.
struct Does<F>(F);

#[async_trait]
impl<F: Fn() + Send + Sync> Commands for Does<F> {
    async fn run(&self, _: Command, _: &RunScope) -> Result<CommandResult, CommandError> {
        (self.0)();
        Ok(CommandResult {
            end: CommandEnd::Exited(0),
            output: String::new(),
            cut: 0,
        })
    }
}

pub fn create(name: &str, text: &str) -> FileChange {
    FileChange::Write {
        path: path(name),
        text: text.into(),
        expected: Expected::Missing,
    }
}

pub fn replace(name: &str, before: &str, text: &str) -> FileChange {
    FileChange::Write {
        path: path(name),
        text: text.into(),
        expected: Expected::Version(FileContent::new(before.into()).version),
    }
}

pub fn delete(name: &str, before: &str) -> FileChange {
    FileChange::Delete {
        path: path(name),
        expected: FileContent::new(before.into()).version,
    }
}
