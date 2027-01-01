//! Puts everything back as it was before the attempt.

use super::{
    kept_files::version,
    log::{Line, Record},
    points::Point,
    stock::take_stock,
    Attempt,
};
use crate::{
    protocol::{PointId, WorkspacePath},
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
            let files = attempt.changed(None)?;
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
            let changed = attempt.changed(None)?;
            settle(changed, &decisions, |file| attempt.swap(file, None))
        })
        .await
    }

    /// The files that are not as they were at this point. `None` when it is gone.
    pub async fn changed_since(
        &self,
        point: PointId,
    ) -> Result<Option<Vec<ChangedFile>>, ChoiceError> {
        let _turn = self.changing.lock().await;
        let attempt = self.clone();
        on_its_own_thread(move || {
            let Some(point) = attempt.point(point)? else {
                return Ok(None);
            };
            Ok(Some(attempt.changed(Some(&point))?))
        })
        .await
    }

    /// Like [`put_back`](Self::put_back), but only to this point. The attempt goes on from there. `None` when the point is
    /// gone, and nothing was changed then.
    pub async fn put_back_to(
        &self,
        point: PointId,
        decisions: &Decisions,
    ) -> Result<Option<Settled>, ChoiceError> {
        let _turn = self.changing.lock().await;
        let (attempt, decisions) = (self.clone(), decisions.clone());
        on_its_own_thread(move || {
            let Some(point) = attempt.point(point)? else {
                return Ok(None);
            };
            let settled = {
                let _turn = attempt.disk.turn();
                let changed = attempt.changed(Some(&point))?;
                settle(changed, &decisions, |file| attempt.swap(file, Some(&point)))?
            };
            attempt.goes_on_from_here(&settled).map_err(file_error)?;
            Ok(Some(settled))
        })
        .await
    }

    /// What was put back is what the attempt left, so that nobody else seems to have changed it. After a crash before this,
    /// the user is asked about these files.
    fn goes_on_from_here(&self, settled: &Settled) -> std::io::Result<()> {
        let mut state = self.state();
        let mut lines = vec![Line::Reopened];
        for path in &settled.done {
            let Some(known) = state.log.records.get(path) else {
                continue;
            };
            let record = Record {
                left: version(&self.disk.folder().join(path.as_str()))?,
                also_by_others: false,
                ..known.clone()
            };
            lines.push(Line::File(path.clone(), Some(record)));
        }
        state.log.write(lines)
    }

    /// Whether a file is not as it was before. When that cannot be found out, one may be.
    pub fn has_changes(&self) -> bool {
        self.changed(None).map_or(true, |files| !files.is_empty())
    }

    /// Every file that is not as it was before the attempt, or at the point.
    pub(super) fn changed(&self, point: Option<&Point>) -> Result<Vec<ChangedFile>, ChangeRefused> {
        let mut state = self.state();
        if !state.log.finished {
            take_stock(self, &mut state);
        }
        let mut changed = Vec::new();
        for (path, record) in &state.log.records {
            let file = self.compare(path, record, point);
            changed.extend(file.map_err(|error| refused(path, error))?);
        }
        Ok(changed)
    }

    /// `None` when the file is as it was before.
    fn compare(
        &self,
        path: &WorkspacePath,
        record: &Record,
        point: Option<&Point>,
    ) -> Result<Option<ChangedFile>, FileError> {
        let after = content(&self.disk.inside(path)?).map_err(file_error)?;
        let before = if let Some(kept) = self.before(path, record, point) {
            let original = content(&kept).map_err(file_error)?;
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

    fn swap(&self, changed: ChangedFile, point: Option<&Point>) -> Result<Swap, ChangeRefused> {
        let path = &changed.path;
        let file = self
            .disk
            .inside(path)
            .map_err(|error| refused(path, error))?;
        match changed.before {
            Some(original) => {
                let state = self.state();
                let record = state.log.records.get(path);
                let kept = record.and_then(|record| self.before(path, record, point));
                let gone = || refused(path, FileError::Unavailable("its original is gone".into()));
                let kept = kept.ok_or_else(gone)?;
                Swap::write(path, file, changed.after, (&original, &kept))
            }
            None => Ok(Swap::remove(path, file, changed.after)),
        }
    }
}
