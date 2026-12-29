//! Works out what each file will hold, before anything is written.

use super::{
    apply_changes::Change,
    replace_text::{replace_text, with_line_ends_of},
};
use crate::{
    protocol::WorkspacePath,
    tools::{
        built_in::answers::{file_problem, short},
        Expected, FileChange, FileContent, FileError, Files,
    },
};

/// One file with all changes of the call.
pub(super) struct Draft {
    path: WorkspacePath,
    /// What it holds on disk. `None` when it does not exist.
    before: Option<FileContent>,
    /// What it will hold. `None` when it will not exist.
    now: Option<String>,
}

/// One draft for each file, or everything that is wrong.
pub(super) async fn draft_all(
    changes: Vec<Change>,
    files: &dyn Files,
) -> Result<Vec<Draft>, Vec<String>> {
    let mut drafts = Vec::new();
    let mut problems = Vec::new();
    if changes.is_empty() {
        problems.push("changes is empty. Give at least one change.".into());
    }
    for (number, change) in (1..).zip(changes) {
        let path = path_of(&change).clone();
        let done = match draft_of(&path, &mut drafts, files).await {
            Ok(draft) => draft.make(change),
            Err(error) => Err(file_problem(&path, &error)),
        };
        if let Err(problem) = done {
            problems.push(format!("Change {number}, {}: {problem}", path.as_str()));
        }
    }
    if problems.is_empty() {
        Ok(drafts)
    } else {
        Err(problems)
    }
}

fn path_of(change: &Change) -> &WorkspacePath {
    match change {
        Change::Replace { path, .. }
        | Change::Create { path, .. }
        | Change::Rewrite { path, .. }
        | Change::Delete { path } => path,
    }
}

/// The draft of this file. Reads the file the first time.
async fn draft_of<'a>(
    path: &WorkspacePath,
    drafts: &'a mut Vec<Draft>,
    files: &dyn Files,
) -> Result<&'a mut Draft, FileError> {
    let place = drafts.iter().position(|draft| draft.path == *path);
    let place = match place {
        Some(place) => place,
        None => {
            drafts.push(Draft::read(path, files).await?);
            drafts.len() - 1
        }
    };
    Ok(&mut drafts[place])
}

impl Draft {
    async fn read(path: &WorkspacePath, files: &dyn Files) -> Result<Self, FileError> {
        let before = match files.read(path).await {
            Ok(content) => Some(content),
            Err(FileError::NotFound) => None,
            Err(error) => return Err(error),
        };
        Ok(Self {
            path: path.clone(),
            now: before.as_ref().map(|content| content.text.clone()),
            before,
        })
    }

    /// Makes one change. Says what is wrong when it is not possible.
    fn make(&mut self, change: Change) -> Result<(), String> {
        let missing = "the file does not exist. Use the kind create, or find it with list_files.";
        self.now = match (change, self.now.as_deref()) {
            (Change::Create { text, .. }, None) => Some(text),
            (Change::Create { .. }, Some(_)) => {
                return Err("the file exists already. Use the kind replace or rewrite.".into());
            }
            (
                Change::Replace {
                    old_text,
                    new_text,
                    everywhere,
                    ..
                },
                Some(now),
            ) => Some(replace_text(now, &old_text, &new_text, everywhere.into())?),
            (Change::Rewrite { text, version, .. }, Some(now)) => {
                self.check_version(&version)?;
                Some(with_line_ends_of(now, &text))
            }
            (Change::Delete { .. }, Some(_)) => None,
            (Change::Replace { .. } | Change::Rewrite { .. } | Change::Delete { .. }, None) => {
                return Err(missing.into());
            }
        };
        Ok(())
    }

    /// The user may have changed the file since the model read it, and rewriting would lose that.
    fn check_version(&self, version: &str) -> Result<(), String> {
        let is_known = |before: &FileContent| short(&before.version) == version;
        if self.before.as_ref().is_some_and(is_known) {
            return Ok(());
        }
        Err(format!(
            "\"{version}\" is not its version now, so it may have changed. Read it again and use the version shown."
        ))
    }

    /// The change to make. `None` when the file stays as it is.
    pub(super) fn change(&self) -> Option<FileChange> {
        let path = self.path.clone();
        match (&self.before, &self.now) {
            (None, None) => None,
            (Some(before), Some(now)) if before.text == *now => None,
            (Some(before), None) => Some(FileChange::Delete {
                path,
                expected: before.version.clone(),
            }),
            (before, Some(now)) => Some(FileChange::Write {
                path,
                text: now.clone(),
                expected: before.as_ref().map_or(Expected::Missing, |before| {
                    Expected::Version(before.version.clone())
                }),
            }),
        }
    }

    /// What happened to the file, for the model.
    pub(super) fn report(&self) -> String {
        let path = self.path.as_str();
        let Some(now) = &self.now else {
            return format!("{path}: deleted");
        };
        let before = self.before.as_ref().map(|before| before.text.as_str());
        let what = match before {
            None => "created".into(),
            Some(before) if before == now => "already as asked".into(),
            Some(before) => changed_lines(before, now),
        };
        let version = FileContent::new(now.clone()).version;
        let total = now.lines().count();
        format!(
            "{path}: {what} ({total} lines, version {})",
            short(&version)
        )
    }
}

/// The lines from the first to the last change.
fn changed_lines(before: &str, now: &str) -> String {
    let (before, now): (Vec<_>, Vec<_>) = (before.lines().collect(), now.lines().collect());
    let same = |(one, other): &(&&str, &&str)| one == other;
    let first = before.iter().zip(&now).take_while(same).count();
    let (before, rest) = (&before[first..], &now[first..]);
    let after = before
        .iter()
        .rev()
        .zip(rest.iter().rev())
        .take_while(same)
        .count();
    match rest.len() - after {
        0 => format!("lines removed after line {first}"),
        1 => format!("line {} changed", first + 1),
        count => format!("lines {}-{} changed", first + 1, first + count),
    }
}
