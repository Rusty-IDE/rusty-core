//! What connects a run with everything around it.

use std::sync::Arc;

use tokio::sync::{broadcast, mpsc, watch};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::run_clock::RunClock;
use crate::{
    protocol::{
        Clock, ConversationId, LiveSender, RunId, RunOutcome, RunScope, Update, UsageMeter,
    },
    run::Inbox,
    session::RunControls,
    tools::{BackgroundJobs, LastingJobs},
};

/// How many updates a reader may fall behind before it has to read the saved ones from the store.
const UPDATES: usize = 1_024;

/// How many messages, or results of jobs, may wait for the run. Whoever sends more waits.
const INBOX: usize = 64;

/// The channels of a new run. Nothing here does any work yet.
pub(super) struct Connections {
    pub scope: RunScope,
    pub controls: RunControls,
    pub inbox: Inbox,
    pub jobs: Arc<BackgroundJobs>,
    pub clock: Arc<RunClock>,
    /// What the small model of the tools uses.
    pub used_by_tools: Arc<UsageMeter>,
    /// What the sub-agents use.
    pub used_by_agents: Arc<UsageMeter>,
    /// Tells everybody that the run is over.
    pub outcome: watch::Sender<Option<RunOutcome>>,
}

impl Connections {
    /// Gives the run its id.
    pub fn new(conversation: ConversationId, clock: Arc<dyn Clock>, jobs: LastingJobs) -> Self {
        Self::stopped_by(CancellationToken::new(), conversation, clock, jobs)
    }

    /// The same for a run that something else can stop too.
    pub fn stopped_by(
        cancel: CancellationToken,
        conversation: ConversationId,
        clock: Arc<dyn Clock>,
        jobs: LastingJobs,
    ) -> Self {
        let run = RunId(Uuid::new_v4());
        let (updates, _) = broadcast::channel(UPDATES);
        let live = updates.clone();
        let scope = RunScope {
            run,
            conversation,
            call: None,
            without: Vec::new(),
            cancel: cancel.clone(),
            // It fails when nobody follows the run at the moment.
            live: LiveSender::new(move |event| drop(live.send(Update::Live(event)))),
        };
        let (to_run, from_app) = mpsc::channel(INBOX);
        let (ended, from_jobs) = mpsc::channel(INBOX);
        let (outcome, over) = watch::channel(None);
        Self {
            jobs: Arc::new(BackgroundJobs::new(scope.clone(), ended, jobs)),
            scope,
            controls: RunControls {
                run,
                conversation,
                inbox: to_run,
                cancel,
                updates,
                outcome: over,
            },
            inbox: Inbox::new(from_app, from_jobs),
            clock: Arc::new(RunClock::new(clock)),
            used_by_tools: Arc::default(),
            used_by_agents: Arc::default(),
            outcome,
        }
    }
}
