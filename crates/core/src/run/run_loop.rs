//! Goes from step to step until the run is over.

use super::{
    next::{Next, NotSaved},
    progress::{Progress, RunState, Used},
    steps::{ask_model, check_finish, finish, prepare_turn, run_tools},
    watcher::Watcher,
    Inbox, Parts,
};
use crate::protocol::{Fact, Reason, RunEvent, RunOutcome, RunPass, RunScope, Usage, UserMessage};

/// A run that is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEnd {
    /// How it ended.
    pub outcome: RunOutcome,
    /// Whether the outcome is the last saved event. It is not when saving itself failed.
    pub is_saved: bool,
    /// What the model said last. An agent that started this one reads it.
    pub answer: String,
    /// Everything that happened.
    pub facts: Vec<Fact>,
    /// What all models used.
    pub used: Usage,
}

/// Works on a request until it is done. The request is in the conversation already.
///
/// The outcome is always the last saved event, unless saving itself fails.
pub async fn run(
    pass: RunPass,
    request: UserMessage,
    inbox: Inbox,
    mut parts: Parts,
    scope: RunScope,
) -> RunEnd {
    let mut state = RunState {
        progress: Progress::new(request, &pass),
        pass,
        used: Used::new(parts.clock.now()),
        inbox,
        watcher: Watcher::default(),
    };
    // Those of earlier runs that still go on were reported then.
    let mut earlier = parts.jobs.running();
    earlier.retain(|info| !info.kind.ends_with_run());
    state.progress.new_jobs(earlier);
    let done = work(&mut state, &mut parts, &scope).await;
    RunEnd {
        is_saved: done.is_ok(),
        outcome: done
            .unwrap_or_else(|problem| RunOutcome::Failed(Reason::new(problem.to_string()))),
        answer: state.progress.answer,
        facts: state.progress.facts,
        used: state.used.models,
    }
}

async fn work(
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<RunOutcome, NotSaved> {
    let mut next = Next::PrepareTurn;
    loop {
        hold_while_paused(state, parts, scope).await?;
        // The only place that ends a stopped run. Whatever a step waits for ends by itself then.
        if scope.cancel.is_cancelled() {
            next = Next::Finish(RunOutcome::Cancelled);
        }
        next = match next {
            Next::PrepareTurn => prepare_turn(state, parts, scope).await?,
            Next::AskModel(input) => ask_model(&input, state, parts, scope).await?,
            Next::RunTools(calls) => run_tools(calls, state, parts, scope).await?,
            Next::CheckFinish => check_finish(state, parts, scope).await?,
            Next::Finish(outcome) => return finish(outcome, state, parts, scope).await,
        };
    }
}

/// Jobs that already run go on, and nothing new starts. The time does not count towards the limit.
async fn hold_while_paused(
    state: &mut RunState,
    parts: &Parts,
    scope: &RunScope,
) -> Result<(), NotSaved> {
    state.inbox.look();
    if !state.inbox.is_paused() {
        return Ok(());
    }
    parts.save(RunEvent::Paused, scope).await?;
    let since = parts.clock.now();
    while state.inbox.is_paused() && !scope.cancel.is_cancelled() {
        tokio::select! {
            () = state.inbox.wait() => {}
            () = scope.cancel.cancelled() => {}
        }
    }
    state.used.paused += (parts.clock.now() - since).to_std().unwrap_or_default();
    parts.save(RunEvent::Resumed, scope).await
}
