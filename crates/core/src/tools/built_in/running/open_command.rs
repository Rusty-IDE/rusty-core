//! Starts a command that goes on after the run, or that the model types into.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::{mpsc, oneshot, watch};

use super::{
    did_not_run,
    start_job::{how_it_goes_on, outcome_of},
    AnsweredCommand,
};
use crate::{
    protocol::{
        Job, JobInfo, JobInput, JobKind, JobWork, Jobs, RunScope, ToolOutcome, ToolProblem,
    },
    tools::{Line, Printed, Talk},
};

/// A command to start this way.
pub(in super::super) struct OpenCommand {
    pub command: AnsweredCommand,
    pub kind: JobKind,
    /// Whether the model will type into it. Otherwise it gets the end of its input at once, because many programs would wait
    /// for more.
    pub takes_input: bool,
}

/// One that runs.
pub(in super::super) struct Opened {
    pub info: JobInfo,
    /// The number of its first process, as far as the system tells.
    pub process: Option<u32>,
}

impl OpenCommand {
    /// Starts it and says how its result arrives.
    pub async fn start(self, jobs: &dyn Jobs, scope: &RunScope) -> ToolOutcome {
        match self.open(jobs, scope).await {
            Ok(opened) => how_it_goes_on(&opened.info),
            Err(why) => why,
        }
    }

    /// Starts it, and waits for the user when they have to allow it. Afterwards the run may be over, and nobody would expect the
    /// question any more.
    pub async fn open(self, jobs: &dyn Jobs, scope: &RunScope) -> Result<Opened, ToolOutcome> {
        let (lines, to_type) = mpsc::channel(1);
        let (printing, mut printed) = watch::channel(Printed::default());
        let input: Arc<dyn JobInput> = Arc::new(Keyboard(lines));
        let job = Job {
            label: self.command.name(),
            kind: self.kind,
            work: Box::new(TalkingCommand {
                command: self.command,
                talk: Talk {
                    lines: to_type,
                    printed: printing,
                },
            }),
            input: self.takes_input.then_some(input),
        };
        let info = jobs.start(job, scope);
        let started = tokio::select! {
            started = printed.wait_for(|printed| printed.started) => {
                started.ok().map(|printed| printed.process)
            }
            () = scope.cancel.cancelled() => None,
        };
        match started {
            Some(process) => Ok(Opened { info, process }),
            None => Err(outcome_of(info.job, jobs).await),
        }
    }
}

struct TalkingCommand {
    command: AnsweredCommand,
    talk: Talk,
}

#[async_trait]
impl JobWork for TalkingCommand {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        self.command.talk(self.talk, scope).await
    }
}

/// Types into it.
struct Keyboard(mpsc::Sender<Line>);

#[async_trait]
impl JobInput for Keyboard {
    async fn say(&self, line: String, scope: &RunScope) -> Result<(), ToolOutcome> {
        let (typed, answer) = oneshot::channel();
        let line = Line {
            text: line,
            scope: scope.clone(),
            typed,
        };
        let sent = self.0.send(line).await.is_ok();
        match answer.await {
            Ok(typed) => typed.map_err(did_not_run),
            Err(_) => Err(ToolOutcome::Failed {
                problem: ToolProblem::WorkFailed,
                text: format!(
                    "The program {}, so nothing was typed. Look at the job.",
                    if sent { "ended meanwhile" } else { "has ended" }
                ),
                facts: Vec::new(),
            }),
        }
    }
}
