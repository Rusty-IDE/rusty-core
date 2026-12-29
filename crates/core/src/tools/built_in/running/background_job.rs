//! The tool that looks after commands in the background.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::shortening::as_on_screen;
use crate::{
    protocol::{
        Access, JobId, JobStatus, Jobs, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem,
        UnknownJob,
    },
    tools::{ToolAbout, TypedTool},
};

/// How many of the last lines of a running job are shown.
const LAST_LINES: usize = 40;

/// Shows and stops background jobs.
pub struct BackgroundJob {
    jobs: Arc<dyn Jobs>,
}

/// Which job, and what to do with it.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobArguments {
    /// The number `run_command` gave it.
    job: u32,
    /// Stop the job. Leave it out to only see what it does.
    #[serde(default)]
    stop: bool,
}

impl BackgroundJob {
    /// Looks after these jobs.
    pub fn new(jobs: Arc<dyn Jobs>) -> Self {
        Self { jobs }
    }

    async fn show(&self, job: JobId) -> Result<String, UnknownJob> {
        let number = job.0;
        Ok(match self.jobs.status(job).await? {
            JobStatus::Running { output } if output.trim().is_empty() => format!(
                "Job {number} has printed nothing yet. It may still wait for the user's approval or for another build."
            ),
            JobStatus::Running { output } => {
                format!("Job {number} still runs. It printed last:\n{}", last_lines(&output))
            }
            JobStatus::Finished(outcome) => {
                format!("Job {number} has ended.\n{}", what_came_of(outcome))
            }
        })
    }

    async fn stop(&self, job: JobId) -> Result<String, UnknownJob> {
        self.jobs.stop(job).await?;
        Ok(format!("Job {} does not run any more.", job.0))
    }

    fn unknown(&self, job: JobId) -> ToolOutcome {
        let running = self.jobs.running();
        let running: Vec<_> = running
            .iter()
            .map(|info| format!("{} ({})", info.job.0, info.label))
            .collect();
        let running = if running.is_empty() {
            "No job runs".into()
        } else {
            format!("These run: {}", running.join(", "))
        };
        ToolOutcome::Failed {
            problem: ToolProblem::BadArguments,
            text: format!(
                "There is no job {}. {running}. Jobs end together with the work that started them.",
                job.0
            ),
            facts: Vec::new(),
        }
    }
}

#[async_trait]
impl TypedTool for BackgroundJob {
    type Arguments = JobArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("background_job".into()),
            description: "Shows what a background job of run_command printed last, or stops it. For a server, or a job \
                          you do not need any more. Do not use it to wait: you are given the result of a job as soon as \
                          it ends."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(60)),
            old_names: vec![ToolName("job_output".into())],
        }
    }

    async fn run(&self, arguments: JobArguments, _: &RunScope) -> ToolOutcome {
        let job = JobId(arguments.job);
        let answer = if arguments.stop {
            self.stop(job).await
        } else {
            self.show(job).await
        };
        match answer {
            Ok(text) => ToolOutcome::Done {
                text,
                facts: Vec::new(),
            },
            Err(UnknownJob(job)) => self.unknown(job),
        }
    }
}

fn last_lines(output: &str) -> String {
    let output = as_on_screen(output);
    let lines: Vec<_> = output.trim_end().lines().collect();
    lines[lines.len().saturating_sub(LAST_LINES)..].join("\n")
}

/// The text of the outcome. Its facts were reported when the job ended.
fn what_came_of(outcome: ToolOutcome) -> String {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => "It was stopped before it was done.".into(),
    }
}
