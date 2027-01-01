//! Places in the middle of an attempt to go back to.
//!
//! A point holds every file that was changed until then. The others are as before the attempt, so they need no room.

use std::{collections::BTreeSet, fs, io, path::PathBuf};

use uuid::Uuid;

use super::{
    attempt::State,
    log::{Line, Record},
    stock::take_stock,
    Attempt,
};
use crate::{
    protocol::{PointId, WorkspacePath},
    tools::files::{
        disk_files::{content, file_error},
        file_source::on_its_own_thread,
        swap::write_whole,
        FileError,
    },
};

/// A point that can be used.
pub(super) struct Point {
    folder: PathBuf,
    /// What was changed until then, files that were deleted included.
    changed: BTreeSet<WorkspacePath>,
}

impl Attempt {
    /// Keeps the files as they are now.
    pub async fn take_point(&self) -> Result<PointId, FileError> {
        let _turn = self.changing.lock().await;
        let attempt = self.clone();
        let taken = on_its_own_thread(move || attempt.keep_point()).await;
        taken.map_err(file_error)
    }

    fn keep_point(&self) -> io::Result<PointId> {
        let mut state = self.state();
        take_stock(self, &mut state);
        self.keep_changed_files(&state)
    }

    /// Begins the next run on work that is finished, when the user has not decided about it yet. All of it can still be undone, and
    /// [`base`](Self::base) tells what is new. Does nothing when the work is not finished.
    pub fn go_on(&self) -> Result<(), FileError> {
        let mut state = self.state();
        if !state.log.finished {
            return Ok(());
        }
        // Nobody looked at the workspace since the work was finished, and a question needs no copy of it.
        let point = self.keep_changed_files(&state).map_err(file_error)?;
        let last = state.log.base;
        let written = state.log.write(vec![Line::GoesOn(point)]);
        written.map_err(file_error)?;
        if let Some(last) = last {
            // What is left of it takes only room.
            drop(fs::remove_dir_all(self.kept.point(last)));
        }
        Ok(())
    }

    /// Where the work began that was not finished before. `None` when that is where the attempt began.
    pub fn base(&self) -> Option<PointId> {
        self.state().log.base
    }

    fn keep_changed_files(&self, state: &State) -> io::Result<PointId> {
        let point = PointId(Uuid::new_v4());
        let folder = self.kept.point(point);
        let changed: Vec<_> = state.log.records.keys().collect();
        for path in &changed {
            let file = self.disk.folder().join(path.as_str());
            if file.is_file() {
                self.kept
                    .keep(&file, &folder.join("files").join(path.as_str()))?;
            }
        }
        // Last, because a point without this list does not count.
        fs::create_dir_all(&folder)?;
        write_whole(&folder.join("changed"), &serde_json::to_vec(&changed)?)?;
        Ok(point)
    }

    /// `None` when it is gone, such as after the user kept the changes.
    pub(super) fn point(&self, point: PointId) -> Result<Option<Point>, FileError> {
        let folder = self.kept.point(point);
        let Some(list) = content(&folder.join("changed")).map_err(file_error)? else {
            return Ok(None);
        };
        let changed = serde_json::from_slice(&list);
        let damaged = |_| FileError::Unavailable("the note about a point is damaged".into());
        let changed = changed.map_err(damaged)?;
        Ok(Some(Point { folder, changed }))
    }

    /// Where the content to go back to is: that of the point, or of before the attempt. `None` when there was no file.
    pub(super) fn before(
        &self,
        path: &WorkspacePath,
        record: &Record,
        point: Option<&Point>,
    ) -> Option<PathBuf> {
        match point.filter(|point| point.changed.contains(path)) {
            Some(point) => {
                let kept = point.folder.join("files").join(path.as_str());
                kept.exists().then_some(kept)
            }
            None => record.existed.then(|| self.kept.original(path)),
        }
    }
}
