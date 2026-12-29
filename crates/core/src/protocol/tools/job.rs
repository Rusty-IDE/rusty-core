//! Work that continues in the background while the agent does something else.

use std::time::Duration;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::protocol::{RunScope, ToolOutcome};

/// How long a run that wants to finish waits for its jobs. Then they are stopped and the model is told, so a
/// test that hangs cannot hold a run forever. A job may take longer while the agent still works.
pub const LONGEST_JOB_WAIT: Duration = Duration::from_secs(30 * 60);

/// The background jobs of one run.
///
/// Every implementation must:
/// - put the result of a finished job into the run's inbox exactly once, so the model reads it at its next
///   turn without asking;
/// - give each job the call and the lost access of the tool that started it, but let it go on when that call is over;
/// - stop every job when the run ends, and leave nothing running;
/// - keep the output of a finished job until the run ends.
///
/// Implementations: the core's own, and a fake for tests.
#[async_trait]
pub trait Jobs: Send + Sync {
    /// Starts a job for the tool call in `scope` and returns at once.
    fn start(&self, job: Job, scope: &RunScope) -> JobId;

    /// The jobs of this run that have not finished. A job is on this list until its result is in the inbox, so a run
    /// that finds neither has missed nothing.
    fn running(&self) -> Vec<JobInfo>;

    /// What a job has done so far.
    async fn status(&self, job: JobId) -> Result<JobStatus, UnknownJob>;

    /// Stops a job and waits until it has ended. Does nothing when it has already.
    async fn stop(&self, job: JobId) -> Result<(), UnknownJob>;
}

/// Something to do in the background.
pub struct Job {
    /// What it is, for the user and the model, such as `cargo test`.
    pub label: String,
    /// Whether it ends by itself.
    pub kind: JobKind,
    /// The work.
    pub work: Box<dyn JobWork>,
}

/// The work of a job. The rules for tools apply: it reports facts and stops when cancelled.
#[async_trait]
pub trait JobWork: Send {
    /// Does the work.
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome;
}

/// Whether a job ends by itself. Decides what happens when the agent wants to finish: the run waits for a job that ends,
/// at most [`LONGEST_JOB_WAIT`], and stops one that does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// It ends by itself, such as a build or a test.
    Ends,
    /// It runs until it is stopped, such as a development server.
    UntilStopped,
}

/// Identifies a job within its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JobId(pub u32);

/// Describes a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobInfo {
    /// The job.
    pub job: JobId,
    /// What it is.
    pub label: String,
    /// Whether it ends by itself.
    pub kind: JobKind,
}

/// How far a job is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStatus {
    /// It still works.
    Running {
        /// The end of what it printed so far.
        output: String,
    },
    /// It ended.
    Finished(ToolOutcome),
}

/// A job that ended, as the model reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobResult {
    /// The job.
    pub info: JobInfo,
    /// How it ended.
    pub outcome: ToolOutcome,
}

/// There is no such job in this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("there is no job {0:?} in this run")]
pub struct UnknownJob(pub JobId);
