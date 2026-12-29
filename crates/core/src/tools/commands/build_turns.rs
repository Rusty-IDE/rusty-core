//! Lets builds of one project wait for each other, because they write into the same folder.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::{Mutex as Turn, OwnedMutexGuard};

use super::CommandError;
use crate::protocol::{LiveEvent, RunScope, WaitingFor};

/// Whose turn it is in each project.
#[derive(Default)]
pub(super) struct BuildTurns {
    projects: Mutex<HashMap<PathBuf, Arc<Turn<()>>>>,
}

impl BuildTurns {
    /// Waits for the builds that came first. The turn ends when the guard is dropped.
    pub(super) async fn take(
        &self,
        project: PathBuf,
        scope: &RunScope,
    ) -> Result<OwnedMutexGuard<()>, CommandError> {
        let turn = {
            let mut projects = self.projects.lock().unwrap_or_else(PoisonError::into_inner);
            projects.entry(project).or_default().clone()
        };
        if let Ok(free) = turn.clone().try_lock_owned() {
            return Ok(free);
        }
        scope.live.send(LiveEvent::Waiting(WaitingFor::OtherBuild));
        tokio::select! {
            mine = turn.lock_owned() => {
                scope.live.send(LiveEvent::WaitOver);
                Ok(mine)
            }
            () = scope.cancel.cancelled() => Err(CommandError::Cancelled),
        }
    }
}

/// The repository a folder belongs to, or the workspace when there is none.
pub(super) fn project_of(folder: &Path, workspace: &Path) -> PathBuf {
    let inside = folder
        .ancestors()
        .take_while(|at| at.starts_with(workspace));
    let mut repositories = inside.filter(|at| at.join(".git").exists());
    repositories.next().unwrap_or(workspace).into()
}
