//! Starts work in the background.

use crate::protocol::{Job, JobId, JobInfo, JobKind, JobStatus, Jobs, RunScope, ToolOutcome};

/// Starts a job and says how its result arrives.
pub(in super::super) fn start_job(jobs: &dyn Jobs, job: Job, scope: &RunScope) -> ToolOutcome {
    how_it_goes_on(&jobs.start(job, scope))
}

/// What the model reads about a job that has started.
pub(super) fn how_it_goes_on(info: &JobInfo) -> ToolOutcome {
    let next = match info.kind {
        JobKind::Ends => {
            "You are given its result as soon as it ends, so do not ask for it. Go on with what does not depend on it. \
             When nothing else is left, end your reply; your work then goes on with the result."
        }
        JobKind::UntilStopped => {
            "It is stopped when your work ends. background_job shows what it prints and can stop it."
        }
        JobKind::GoesOn => {
            "It goes on after your reply, until it ends or Rusty closes. Look once with background_job whether it began \
             well. Then do not wait: tell the user what runs and how long it may take, and end your reply. You are given its \
             result when it ends, or with the next message of the user."
        }
    };
    ToolOutcome::Done {
        text: format!(
            "Job {} runs in the background: {}\n{next}",
            info.job.0, info.label
        ),
        facts: Vec::new(),
    }
}

/// Stops a job that did not get anywhere, and says why it ended.
pub(in super::super) async fn outcome_of(job: JobId, jobs: &dyn Jobs) -> ToolOutcome {
    jobs.stop(job).await.ok();
    match jobs.status(job).await {
        Ok(JobStatus::Finished(outcome)) => outcome,
        Ok(JobStatus::Running { .. }) | Err(_) => ToolOutcome::Stopped { facts: Vec::new() },
    }
}
