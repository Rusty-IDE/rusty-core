//! Step 4: decide whether the work is done.

use futures::future::join_all;
use tokio::time::{sleep_until, Instant};

use super::review_goal::review_goal;
use crate::{
    protocol::{
        CheckName, CheckReport, CheckResult, JobInfo, JobKind, Jobs, LiveEvent, RunEvent, RunScope,
        WaitingFor, LONGEST_JOB_WAIT,
    },
    run::{
        next::{Next, NotSaved},
        progress::{Progress, RunState},
        Parts, WorkDone,
    },
};

/// Looks at four things, in this order:
/// 1. Something in the inbox: prepare another turn. The run never finishes over an unread message or result.
/// 2. Background jobs that end by themselves: wait for them, at most [`LONGEST_JOB_WAIT`]. Then they are stopped and the
///    model is told. A message ends the wait. Jobs that run until stopped, or go on after the run, do not hold it up.
/// 3. The finish checks that apply. When one does not pass, the model reads what is missing and gets another round.
///
/// After the last round a run without a goal completes and names the checks that did not pass. A check that could not run never sends
/// the agent back; the saved report tells the user. One that sends the agent back only once is named in the end when it still
/// does not pass.
///
/// 4. The goal, when the chat has one: a reviewer says whether it is reached.
///
/// Next: finish, or prepare another turn.
pub(in crate::run) async fn check_finish(
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    wait_for_jobs(state, parts, scope).await?;
    if !state.inbox.is_empty() || scope.cancel.is_cancelled() {
        return Ok(Next::PrepareTurn);
    }
    let reports = check_all(state, parts, scope).await;
    // The checks can take minutes, and a job that goes on may have ended meanwhile.
    state.inbox.look();
    if !state.inbox.is_empty() || scope.cancel.is_cancelled() {
        return Ok(Next::PrepareTurn);
    }
    let missing: Vec<_> = reports.iter().filter_map(missing).collect();
    if !reports.is_empty() {
        parts.save(RunEvent::FinishChecked(reports), scope).await?;
    }
    let sends_back = missing
        .iter()
        .any(|(check, _)| parts.sends_back(check, &state.progress));
    let names: Vec<_> = missing.iter().map(|(check, _)| check.clone()).collect();
    if !sends_back || !state.progress.another_round(&names) {
        return review_goal(names, state, parts, scope).await;
    }
    for (CheckName(check), text) in missing {
        parts
            .advise(&check, text, "a finish check did not pass")
            .await?;
    }
    Ok(Next::PrepareTurn)
}

/// Returns when no job is left to wait for, when something arrived, or when the run is stopped.
async fn wait_for_jobs(
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<(), NotSaved> {
    let deadline = Instant::now() + LONGEST_JOB_WAIT;
    loop {
        // In this order: a job counts as running until its result is in the inbox.
        let mut jobs = parts.jobs.running();
        state.inbox.look();
        jobs.retain(|info| info.kind == JobKind::Ends);
        if jobs.is_empty() || !state.inbox.is_empty() || scope.cancel.is_cancelled() {
            return Ok(());
        }
        let waiting = WaitingFor::Jobs(jobs.clone());
        scope.live.send(LiveEvent::Waiting(waiting));
        tokio::select! {
            () = state.inbox.wait() => {}
            () = scope.cancel.cancelled() => {}
            () = sleep_until(deadline) => {
                stop_jobs(&jobs, parts.jobs.as_ref()).await;
                let text = "Background jobs were stopped, because they ran for 30 minutes after you wanted to finish.";
                parts.advise("jobs", text.into(), "the run waited too long").await?;
                while state.inbox.is_empty() {
                    state.inbox.wait().await;
                }
            }
        }
        scope.live.send(LiveEvent::WaitOver);
    }
}

/// Stops these jobs together. Their results reach the inbox.
pub(super) async fn stop_jobs(jobs: &[JobInfo], all: &dyn Jobs) {
    // One that is unknown is over.
    drop(join_all(jobs.iter().map(|info| all.stop(info.job))).await);
}

async fn check_all(state: &RunState, parts: &Parts, scope: &RunScope) -> Vec<CheckReport> {
    let work = WorkDone {
        requests: &state.progress.requests,
        facts: &state.progress.facts,
        workflow: state.progress.workflow.as_ref(),
        answer: &state.progress.answer,
    };
    let mut reports = Vec::new();
    for check in parts
        .finish_checks
        .iter()
        .filter(|check| check.applies(&work))
    {
        reports.push(CheckReport {
            check: check.name().clone(),
            result: check.check(&work, scope).await,
        });
    }
    reports
}

impl Parts {
    /// Whether the agent has to go on because of this check, which did not pass.
    fn sends_back(&self, check: &CheckName, progress: &Progress) -> bool {
        let mut checks = self.finish_checks.iter();
        let is_once = checks.any(|one| one.name() == check && one.sends_back_once());
        !(is_once && progress.was_sent_back_by(check))
    }
}

fn missing(report: &CheckReport) -> Option<(CheckName, String)> {
    match &report.result {
        CheckResult::NotFinished { text } => Some((report.check.clone(), text.clone())),
        CheckResult::Passed | CheckResult::CouldNotRun(_) => None,
    }
}
