//! The changes of a run while it works.

use super::{Attempt, ChangedFile, ChoiceError, VirtualFiles};
use crate::protocol::{PointId, WorkspacePath};

/// What a chat changed since the work began that is not finished. What was finished before is not in it, also when the user has not
/// decided about it yet, because nobody asked this run for that. The run writes to the same ones, so nothing is missing here.
#[derive(Clone)]
pub enum OpenChanges {
    /// Made in the project.
    Real(Attempt),
    /// Only saved beside the chat, as in virtual mode.
    Drafts(VirtualFiles),
}

impl OpenChanges {
    /// Every file that is not as it was before the work, also those a command changed. What was changed before that is not
    /// in it, such as work the user did not commit yet.
    pub async fn files(&self) -> Result<Vec<ChangedFile>, ChoiceError> {
        let attempt = match self {
            Self::Real(attempt) => attempt,
            Self::Drafts(files) => return Ok(files.waiting().await?),
        };
        if let Some(base) = attempt.base() {
            if let Some(files) = attempt.changed_since(base).await? {
                return Ok(files);
            }
        }
        Ok(attempt.changes().await?.files)
    }

    /// The files that changed since a point, or since the work began. `None` when that is not known.
    pub async fn since(&self, point: Option<PointId>) -> Option<Vec<WorkspacePath>> {
        let files = match (self, point) {
            (Self::Real(attempt), Some(point)) => attempt.changed_since(point).await.ok()??,
            (Self::Real(_) | Self::Drafts(_), _) => self.files().await.ok()?,
        };
        Some(files.into_iter().map(|file| file.path).collect())
    }

    /// Keeps the files as they are now. `None` when that did not work, or when they are only drafts.
    pub async fn take_point(&self) -> Option<PointId> {
        match self {
            Self::Real(attempt) => attempt.take_point().await.ok(),
            Self::Drafts(_) => None,
        }
    }

    /// Whether the files on the disk do not have them.
    pub fn are_drafts(&self) -> bool {
        matches!(self, Self::Drafts(_))
    }
}
