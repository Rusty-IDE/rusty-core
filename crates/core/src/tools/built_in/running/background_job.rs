//! The tool that looks after commands in the background.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    shortening::as_on_screen,
    wait_for_job::{Awaited, Waited},
};
use crate::{
    protocol::{
        Access, JobId, JobStatus, Jobs, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem,
        UnknownJob,
    },
    tools::{ToolAbout, TypedTool},
};

/// How many of the last lines of a running job are shown.
const LAST_LINES: usize = 40;

/// How long to wait when the model does not say.
const USUAL_WAIT: Duration = Duration::from_secs(60);

/// The longest wait of one call. A message of the user is read only afterwards.
const LONGEST_WAIT: Duration = Duration::from_secs(10 * 60);

/// How long a program has to react to a line.
const REACTION: Duration = Duration::from_secs(1);

/// Shows and stops background jobs, waits for them and types into them.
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
    /// Types this line into it, when it was started with takes_input.
    type_line: Option<String>,
    /// Waits until it has printed this. After type_line, only what it prints from then on counts.
    until_text: Option<String>,
    /// Waits until a program on this computer accepts connections on this port.
    until_port: Option<u16>,
    /// Waits at most this long, until the text, the port or the end of the job. 60 when left out and one of them is set, and at
    /// most 600.
    wait_seconds: Option<u64>,
}

impl JobArguments {
    /// How long to wait, if at all.
    fn wait(&self) -> Option<Duration> {
        let waits = self.until_text.is_some() || self.until_port.is_some();
        let asked = self.wait_seconds.map(Duration::from_secs);
        let asked = asked.or(waits.then_some(USUAL_WAIT));
        let typed = self.type_line.as_ref().map(|_| REACTION);
        Some(asked.or(typed)?.min(LONGEST_WAIT))
    }
}

impl BackgroundJob {
    /// Looks after these jobs.
    pub fn new(jobs: Arc<dyn Jobs>) -> Self {
        Self { jobs }
    }

    async fn show(&self, job: JobId) -> Result<String, UnknownJob> {
        let number = job.0;
        Ok(match self.jobs.status(job).await? {
            JobStatus::Running { output, .. } if output.trim().is_empty() => format!(
                "Job {number} has printed nothing yet. It may still wait for the user's approval or for another build."
            ),
            JobStatus::Running { output, .. } => {
                format!("Job {number} still runs. It printed last:\n{}", last_lines(&output))
            }
            JobStatus::Finished(outcome) => {
                format!("Job {number} has ended.\n{}", what_came_of(outcome))
            }
        })
    }

    async fn stop(&self, job: JobId) -> Result<ToolOutcome, UnknownJob> {
        self.jobs.stop(job).await?;
        Ok(done(format!("Job {} does not run any more.", job.0)))
    }

    async fn type_and_wait(
        &self,
        arguments: JobArguments,
        scope: &RunScope,
    ) -> Result<ToolOutcome, UnknownJob> {
        let job = JobId(arguments.job);
        let waits = arguments.wait();
        let mut printed_before = 0;
        if let Some(line) = arguments.type_line {
            if let JobStatus::Running { printed, .. } = self.jobs.status(job).await? {
                printed_before = printed;
            }
            if let Err(why) = self.type_line(job, line, scope).await? {
                return Ok(why);
            }
        }
        let Some(longest) = waits else {
            return Ok(done(self.show(job).await?));
        };
        let awaited = Awaited {
            text: arguments.until_text,
            printed_before,
            port: arguments.until_port,
            longest,
        };
        let came = match awaited.wait(job, self.jobs.as_ref(), scope).await? {
            Waited::Cancelled => return Ok(ToolOutcome::Stopped { facts: Vec::new() }),
            // The result is on its way.
            Waited::Ended => {
                return Ok(done(format!(
                    "Job {} has ended. Its result follows.",
                    job.0
                )))
            }
            Waited::Printed(text) => format!("It printed {text:?}."),
            Waited::Reached(port) => format!("Port {port} accepts connections."),
            Waited::TooLong(time) => {
                format!("Waited {} seconds, and it still goes on.", time.as_secs())
            }
        };
        Ok(done(format!("{came}\n{}", self.show(job).await?)))
    }

    /// The inner error is for the model.
    async fn type_line(
        &self,
        job: JobId,
        line: String,
        scope: &RunScope,
    ) -> Result<Result<(), ToolOutcome>, UnknownJob> {
        let Some(input) = self.jobs.input(job)? else {
            return Ok(Err(ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: format!(
                    "Job {} takes no input. Stop it, and start it again with takes_input.",
                    job.0
                ),
                facts: Vec::new(),
            }));
        };
        Ok(input.say(line, scope).await)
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
                "There is no job {}. {running}. Most jobs end together with the work that started them, and all when Rusty closes.",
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
            description: "Shows what a background job of run_command printed last, stops it, types a line into it, or waits \
                          until it has come far enough, such as a server that is ready. Do not wait for the end of a \
                          job: you are given its result as soon as it ends."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: vec![ToolName("job_output".into())],
        }
    }

    async fn run(&self, arguments: JobArguments, scope: &RunScope) -> ToolOutcome {
        let answer = if arguments.stop {
            self.stop(JobId(arguments.job)).await
        } else {
            self.type_and_wait(arguments, scope).await
        };
        answer.unwrap_or_else(|UnknownJob(job)| self.unknown(job))
    }
}

fn done(text: String) -> ToolOutcome {
    ToolOutcome::Done {
        text,
        facts: Vec::new(),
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
