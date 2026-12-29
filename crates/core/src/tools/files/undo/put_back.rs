//! Puts everything back as it was before the attempt.

use super::{log::Record, stock::take_stock, Attempt};
use crate::{
    protocol::WorkspacePath,
    tools::files::{
        choice::{
            refused, settle, ChangedFile, Changes, ChoiceError, Decisions, Place, Settled, Since,
        },
        disk_files::{content, file_error},
        file_source::on_its_own_thread,
        interface::version_of,
        swap::Swap,
        ChangeRefused, FileError,
    },
};

impl Attempt {
    /// What would be put back now.
    pub async fn changes(&self) -> Result<Changes, ChangeRefused> {
        let _turn = self.changing.lock().await;
        let attempt = self.clone();
        on_its_own_thread(move || {
            let files = attempt.changed()?;
            let log = &attempt.state().log;
            Ok(Changes {
                files,
                place: Place::InTheProject,
                may_be_more: log.missed,
                run_finished: log.finished,
            })
        })
        .await
    }

    /// Makes every file as it was before the attempt, or changes nothing. A file that someone else changed too needs a
    /// decision.
    ///
    /// No run may work in the workspace. After a crash in the middle it can simply be asked again.
    pub async fn put_back(&self, decisions: &Decisions) -> Result<Settled, ChoiceError> {
        let _turn = self.changing.lock().await;
        let (attempt, decisions) = (self.clone(), decisions.clone());
        on_its_own_thread(move || {
            let _turn = attempt.disk.turn();
            settle(attempt.changed()?, &decisions, |file| attempt.swap(file))
        })
        .await
    }

    /// Every file that is not as it was before.
    fn changed(&self) -> Result<Vec<ChangedFile>, ChangeRefused> {
        let mut state = self.state();
        if !state.log.finished {
            take_stock(self, &mut state);
        }
        let mut changed = Vec::new();
        for (path, record) in &state.log.records {
            let file = self.compare(path, record);
            changed.extend(file.map_err(|error| refused(path, error))?);
        }
        Ok(changed)
    }

    /// `None` when the file is as it was before.
    fn compare(
        &self,
        path: &WorkspacePath,
        record: &Record,
    ) -> Result<Option<ChangedFile>, FileError> {
        let after = content(&self.disk.inside(path)?).map_err(file_error)?;
        let before = if record.existed {
            let original = content(&self.kept.original(path)).map_err(file_error)?;
            let missing = || FileError::Unavailable("its original is gone".into());
            Some(original.ok_or_else(missing)?)
        } else {
            None
        };
        if after == before {
            return Ok(None);
        }
        let is_as_left = after.as_deref().map(version_of) == record.left && !record.also_by_others;
        let since = if is_as_left {
            Since::Nothing
        } else {
            Since::ChangedByOthers
        };
        Ok(Some(ChangedFile {
            path: path.clone(),
            by: record.by,
            since,
            before,
            after,
        }))
    }

    fn swap(&self, changed: ChangedFile) -> Result<Swap, ChangeRefused> {
        let path = &changed.path;
        let file = self
            .disk
            .inside(path)
            .map_err(|error| refused(path, error))?;
        match changed.before {
            Some(original) => {
                let kept = self.kept.original(path);
                Swap::write(path, file, changed.after, (&original, &kept))
            }
            None => Ok(Swap::remove(path, file, changed.after)),
        }
    }
}
