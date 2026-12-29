//! The runs that work right now in this app.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;

use crate::{
    protocol::{ConversationId, RunId, RunOutcome, Update},
    run::InboxSender,
};

/// How to steer and follow one run. Can be copied, so several windows can follow the same run.
#[derive(Debug, Clone)]
pub struct RunControls {
    /// The run.
    pub run: RunId,
    /// The chat it works in.
    pub conversation: ConversationId,
    /// Messages for it.
    pub inbox: InboxSender,
    /// Stops it.
    pub cancel: CancellationToken,
    /// What it reports. A reader that falls behind misses some, and reads saved ones from the store instead.
    pub updates: broadcast::Sender<Update>,
    /// How it ended. `None` until it is over and the chat is free for the next run.
    pub outcome: watch::Receiver<Option<RunOutcome>>,
}

impl RunControls {
    /// Waits until the run is over and the chat is free.
    pub async fn over(&self) -> RunOutcome {
        let mut outcome = self.outcome.clone();
        let ended = outcome.wait_for(Option::is_some).await;
        // Nobody can tell any more when the app is closing.
        let ended = ended.map_or(None, |ended| ended.clone());
        ended.unwrap_or(RunOutcome::Interrupted)
    }
}

/// Finds a run, for an app that lost its handle and for who has something to report about it. Sub-agents are here too.
///
/// It only helps to reach a run. The lease decides who may use a conversation.
#[derive(Debug, Clone, Default)]
pub struct ActiveRuns(Arc<Mutex<HashMap<RunId, RunControls>>>);

impl ActiveRuns {
    /// Adds a run that starts.
    pub fn add(&self, controls: RunControls) {
        self.runs().insert(controls.run, controls);
    }

    /// The run of a conversation, if one works in this app.
    pub fn find(&self, conversation: ConversationId) -> Option<RunControls> {
        let runs = self.runs();
        let mut runs = runs.values();
        runs.find(|run| run.conversation == conversation).cloned()
    }

    /// Any run that works in this app.
    pub fn any(&self) -> Option<RunId> {
        self.runs().keys().next().copied()
    }

    /// Shows an update of a run to everybody who follows it.
    pub fn show(&self, run: RunId, update: Update) {
        if let Some(controls) = self.runs().get(&run) {
            // It fails when nobody follows the run at the moment.
            drop(controls.updates.send(update));
        }
    }

    /// Removes a run that ended.
    pub fn remove(&self, run: RunId) {
        self.runs().remove(&run);
    }

    fn runs(&self) -> MutexGuard<'_, HashMap<RunId, RunControls>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
