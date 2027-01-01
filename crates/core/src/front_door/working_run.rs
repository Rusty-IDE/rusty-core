//! The task in which a run works.

use std::sync::Arc;

use super::{connections::Connections, parts::CoreParts};
use crate::{
    protocol::{ConversationId, Reason, RunEvent, RunOutcome, RunPass, Usage, UserMessage},
    run::{run, Parts, RunEnd},
    session::KeptLease,
};

/// A run that was let in and has everything it needs.
pub(super) struct ReadyRun {
    pub pass: RunPass,
    pub request: UserMessage,
    pub parts: Parts,
    pub connections: Connections,
}

/// Works until the run is over, and then cleans up, whatever happened. Whoever follows the run is told last, so that the
/// chat is free by then.
pub(super) async fn work(ready: ReadyRun, lease: KeptLease, core: Arc<CoreParts>) -> RunEnd {
    let Connections {
        scope,
        inbox,
        outcome,
        jobs,
        ..
    } = ready.connections;
    jobs.begin();
    let (id, chat) = (scope.run, scope.conversation);
    let loops = run(ready.pass, ready.request, inbox, ready.parts, scope.clone());
    // A task of its own, so that a bug in it cannot skip the cleaning up.
    let end = tokio::spawn(loops).await.unwrap_or_else(|_| broken());
    // Stops what may still work after a bug.
    scope.cancel.cancel();

    let finished = RunEvent::Finished(end.outcome.clone());
    let is_saved = end.is_saved || core.events.append(id, &finished).await.is_ok();
    if matches!(end.outcome, RunOutcome::Completed { .. }) {
        run_completed(chat, core.clone()).await;
    }
    core.active.remove(id);
    // Without its last event the run keeps its lease until that ends, so that it is closed as interrupted then.
    if is_saved {
        lease.release().await;
    }
    outcome.send_replace(Some(end.outcome.clone()));
    end
}

pub(super) fn broken() -> RunEnd {
    RunEnd {
        outcome: RunOutcome::Failed(Reason::new("the core has a bug, and this run met it")),
        is_saved: false,
        answer: String::new(),
        facts: Vec::new(),
        used: Usage::default(),
    }
}

/// Notes that the work is done. When that fails, it stays open and the next run goes on with it, which loses nothing.
///
/// A plan is one piece of work, so it stays open until its last milestone. Otherwise the points to go back to would be gone with the
/// next message.
async fn run_completed(chat: ConversationId, core: Arc<CoreParts>) {
    let Ok(saved) = core.chat(chat).await else {
        return;
    };
    let plan = saved.work_notes().workflow;
    if plan.is_some_and(|plan| plan.is_unfinished_plan()) {
        return;
    }
    let noted = tokio::task::spawn_blocking(move || core.workspace.changes(chat).finish());
    drop(noted.await);
}
