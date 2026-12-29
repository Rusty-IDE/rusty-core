//! Starts work in the background.

use crate::protocol::{Job, JobKind, Jobs, RunScope, ToolOutcome};

/// Starts a job and says how its result arrives.
pub(in super::super) fn start_job(jobs: &dyn Jobs, job: Job, scope: &RunScope) -> ToolOutcome {
    let label = job.label.clone();
    let next = match job.kind {
        JobKind::Ends => {
            "You are given its result as soon as it ends, so do not ask for it. Go on with what does not depend on it. \
             When nothing else is left, end your reply; your work then goes on with the result."
        }
        JobKind::UntilStopped => {
            "It is stopped when your work ends. background_job shows what it prints and can stop it."
        }
    };
    let number = jobs.start(job, scope).0;
    ToolOutcome::Done {
        text: format!("Job {number} runs in the background: {label}\n{next}"),
        facts: Vec::new(),
    }
}
