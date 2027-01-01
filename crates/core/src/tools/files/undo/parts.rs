//! Keeps or undoes a part of what was changed in one file. The rest stays open.
//!
//! The app says what the file holds then, because it knows which lines the user picked. It also says what it showed, so
//! nothing is decided about a file that has changed meanwhile.

use super::{
    log::{Line, Record},
    Attempt,
};
use crate::{
    protocol::WorkspacePath,
    tools::files::{
        choice::{refused, ChangedFile, ChoiceError, Since},
        disk_files::file_error,
        file_source::on_its_own_thread,
        interface::version_of,
        swap::{swap_all, write_whole, Swap},
        ChangeRefused,
    },
};

/// What to do with a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartChoice {
    /// It can no longer be undone. The file stays as it is.
    Keep,
    /// The file is changed.
    Undo,
}

/// A part of what was changed in one file. `None` is a file that does not exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The file.
    pub path: WorkspacePath,
    /// What it held before the work, as the user saw it.
    pub before: Option<Vec<u8>>,
    /// What it holds now, as the user saw it.
    pub after: Option<Vec<u8>>,
    /// To keep the part: what was before, with this part in it. To undo it: what is now, without it.
    pub rest: Option<Vec<u8>>,
}

impl Attempt {
    /// Keeps or undoes a part. Fails with `NotDecided` when the file is not as the user saw it.
    ///
    /// No run may work in the workspace when something is undone.
    pub async fn settle_part(&self, choice: PartChoice, part: Part) -> Result<(), ChoiceError> {
        let _turn = self.changing.lock().await;
        let attempt = self.clone();
        on_its_own_thread(move || {
            let _turn = attempt.disk.turn();
            let is_it = |file: &ChangedFile| {
                file.path == part.path && file.before == part.before && file.after == part.after
            };
            let changed = attempt.changed(None)?.into_iter().find(is_it);
            let file = changed.ok_or_else(|| ChoiceError::NotDecided(vec![part.path.clone()]))?;
            match choice {
                PartChoice::Keep => attempt.keep_part(&file, part.rest)?,
                PartChoice::Undo => attempt.undo_part(file, part.rest)?,
            }
            Ok(())
        })
        .await
    }

    /// The original moves on, so what is kept is no change any more.
    fn keep_part(&self, file: &ChangedFile, rest: Option<Vec<u8>>) -> Result<(), ChangeRefused> {
        let path = &file.path;
        let failed = |error| refused(path, file_error(error));
        let is_all = rest == file.after;
        if let Some(rest) = rest.as_ref().filter(|_| !is_all) {
            write_whole(&self.kept.original(path), rest).map_err(failed)?;
        }
        let mut state = self.state();
        let known = state.log.records.get(path).filter(|_| !is_all);
        let record = known.map(|known| Record {
            existed: rest.is_some(),
            ..known.clone()
        });
        let lines = vec![Line::File(path.clone(), record), Line::Kept(path.clone())];
        state.log.write(lines).map_err(failed)
    }

    fn undo_part(&self, file: ChangedFile, rest: Option<Vec<u8>>) -> Result<(), ChangeRefused> {
        let path = file.path;
        let place = self.disk.inside(&path);
        let place = place.map_err(|error| refused(&path, error))?;
        let original = self.kept.original(&path);
        let like = if place.exists() { &place } else { &original };
        let swap = match &rest {
            Some(rest) => Swap::write(&path, place.clone(), file.after, (rest, like))?,
            None => Swap::remove(&path, place.clone(), file.after),
        };
        swap_all(vec![swap])?;
        // After a crash before this, the user is asked about the file.
        let mut state = self.state();
        let known = state.log.records.get(&path);
        let record = known.filter(|_| rest != file.before).map(|known| Record {
            left: rest.as_deref().map(version_of),
            also_by_others: file.since == Since::ChangedByOthers,
            ..known.clone()
        });
        let written = state.log.write(vec![Line::File(path.clone(), record)]);
        written.map_err(|error| refused(&path, file_error(error)))
    }
}
