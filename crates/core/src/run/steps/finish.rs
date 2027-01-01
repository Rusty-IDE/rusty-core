//! Step 5: end the run.

use super::{check_finish::stop_jobs, prepare_turn::add_result};
use crate::{
    protocol::{JobInfo, RunEvent, RunOutcome, RunScope},
    run::{next::NotSaved, progress::RunState, Parts},
};

/// Stops the background jobs that end with the run, gives back messages that were not read, and saves the outcome as the last event.
///
/// What the jobs did until then is saved, because the next run has to know it. The caller frees the conversation.
pub(in crate::run) async fn finish(
    outcome: RunOutcome,
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<RunOutcome, NotSaved> {
    stop_jobs(&jobs_of_run(parts), parts.jobs.as_ref()).await;
    while !jobs_of_run(parts).is_empty() {
        state.inbox.wait().await;
    }
    state.inbox.close();
    for result in state.inbox.take_results() {
        add_result(result, state, parts, scope).await?;
    }
    let unread = state.inbox.take_messages();
    if !unread.is_empty() {
        parts
            .save(RunEvent::MessagesReturned(unread), scope)
            .await?;
    }
    parts
        .save(RunEvent::Finished(outcome.clone()), scope)
        .await?;
    Ok(outcome)
}

fn jobs_of_run(parts: &Parts) -> Vec<JobInfo> {
    let mut jobs = parts.jobs.running();
    jobs.retain(|info| info.kind.ends_with_run());
    jobs
}
