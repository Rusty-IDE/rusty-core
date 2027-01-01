//! What an attempt has changed, written down so that a crash loses nothing.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::protocol::{FileVersion, PointId, WorkspacePath};

/// Who changed a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangedBy {
    /// Only tools, which said so before.
    Tool,
    /// It changed while a command ran. That was probably the command, but the user may have saved it then.
    Command,
}

/// What happened to one file since the attempt began.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    /// Whether there is an original.
    pub existed: bool,
    /// What the attempt left. `None` when it deleted the file.
    pub left: Option<FileVersion>,
    pub by: ChangedBy,
    /// Whether someone else changed it between two changes of the attempt.
    pub also_by_others: bool,
}

/// One line of the log. Later lines replace earlier ones.
#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Line {
    /// What is known about a file. `None` when it was not changed after all.
    File(WorkspacePath, Option<Record>),
    /// Whether a command ran since the workspace was last looked at.
    CommandRan(bool),
    /// Some changes of commands may not be known.
    Missed,
    /// The run finished its work. The attempt only waits to be undone or forgotten.
    Finished,
    /// It goes on after all, because the user went back into the middle of it.
    Reopened,
    /// The next run goes on with it, because the user has not decided yet. The point is where that run began.
    GoesOn(PointId),
    /// The user kept a part of what was changed in this file, or all of it.
    Kept(WorkspacePath),
}

/// The log and what it says.
pub(super) struct Log {
    file: File,
    pub records: BTreeMap<WorkspacePath, Record>,
    pub command_ran: bool,
    pub missed: bool,
    pub finished: bool,
    /// Where the work began that the user has not seen finished. `None` when that is the beginning of the attempt.
    pub base: Option<PointId>,
    /// The files of which the user kept something already.
    pub kept: BTreeSet<WorkspacePath>,
}

impl Log {
    /// Reads the log, or begins one.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::options().create(true).append(true).open(path)?;
        let mut text = fs::read_to_string(path)?;
        // The app may have stopped while it wrote the last line. What that announced has not happened.
        text.truncate(text.rfind('\n').map_or(0, |end| end + 1));
        file.set_len(text.len() as u64)?;
        let mut log = Self {
            file,
            records: BTreeMap::new(),
            command_ran: false,
            missed: false,
            finished: false,
            base: None,
            kept: BTreeSet::new(),
        };
        for line in text.lines() {
            match serde_json::from_str(line) {
                Ok(line) => log.apply(line),
                Err(_) => log.missed = true,
            }
        }
        Ok(log)
    }

    /// Writes lines down, and only then goes by them.
    pub fn write(&mut self, lines: Vec<Line>) -> io::Result<()> {
        if lines.is_empty() {
            return Ok(());
        }
        let mut text = String::new();
        for line in &lines {
            text.push_str(&serde_json::to_string(line)?);
            text.push('\n');
        }
        self.file.write_all(text.as_bytes())?;
        self.file.sync_data()?;
        lines.into_iter().for_each(|line| self.apply(line));
        Ok(())
    }

    fn apply(&mut self, line: Line) {
        match line {
            Line::File(path, Some(record)) => {
                self.records.insert(path, record);
            }
            Line::File(path, None) => {
                self.records.remove(&path);
            }
            Line::CommandRan(ran) => self.command_ran = ran,
            Line::Missed => self.missed = true,
            Line::Finished => self.finished = true,
            Line::Reopened => self.finished = false,
            Line::GoesOn(point) => {
                self.finished = false;
                // A job of the last run may still work. What it does now is not seen, as before.
                self.command_ran = false;
                self.base = Some(point);
            }
            Line::Kept(path) => drop(self.kept.insert(path)),
        }
    }
}
