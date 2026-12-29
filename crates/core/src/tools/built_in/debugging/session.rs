//! An open debugger: type a line, wait for the answer.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{timeout_at, Instant},
};

use super::known::has_answered;
use crate::{
    protocol::{
        Command, Fact, Job, JobId, JobKind, JobStatus, JobWork, Jobs, RunScope, ToolOutcome,
    },
    tools::{
        built_in::running::did_not_run, debugger_of, CommandEnd, CommandError, Commands, Line,
        Printed, Talk,
    },
};

/// How long it must print nothing before an answer counts as complete. Some print a prompt first and the answer after it.
const QUIET: Duration = Duration::from_millis(600);

/// A debugger that is open. The program is a background job, so it ends with the run and the user sees it.
pub(super) struct Session {
    pub command: Command,
    pub job: JobId,
    lines: mpsc::Sender<Line>,
    printed: watch::Receiver<Printed>,
    /// How many bytes of the output the model knows.
    read: usize,
}

/// What came after a line.
pub(super) struct Answer {
    pub text: String,
    pub state: State,
}

/// What the debugger does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    /// It waits for the next line.
    Ready,
    /// The time was over before it answered. Mostly the program runs and has not reached a breakpoint.
    Working,
    /// It is closed.
    Ended,
}

impl Session {
    /// Starts it, and waits for the user when they have to allow it. An outcome when it did not start.
    pub async fn open(
        command: Command,
        commands: Arc<dyn Commands>,
        jobs: &dyn Jobs,
        scope: &RunScope,
    ) -> Result<Self, ToolOutcome> {
        let (lines, to_type) = mpsc::channel(1);
        let (printing, mut printed) = watch::channel(Printed::default());
        let work = OpenDebugger {
            command: command.clone(),
            commands,
            talk: Talk {
                lines: to_type,
                printed: printing,
            },
        };
        let job = Job {
            label: command.in_one_line(),
            kind: JobKind::UntilStopped,
            work: Box::new(work),
        };
        let job = jobs.start(job, scope);
        // Nobody can print any more when it was refused or could not start.
        if printed.wait_for(|printed| printed.started).await.is_err() {
            return Err(outcome_of(job, jobs).await);
        }
        Ok(Self {
            command,
            job,
            lines,
            printed,
            read: 0,
        })
    }

    /// Whether nothing was read from it yet.
    pub fn is_new(&self) -> bool {
        self.read == 0
    }

    /// Types a line. What was printed since the last answer is returned first, because it does not belong to this line.
    pub async fn say(&mut self, text: &str) -> Result<String, CommandError> {
        let earlier = self.take();
        let (typed, answer) = oneshot::channel();
        let line = Line {
            text: text.into(),
            typed,
        };
        // Both fail when it has ended meanwhile, which `listen` then tells.
        if self.lines.send(line).await.is_ok() {
            answer.await.unwrap_or(Ok(()))?;
        }
        Ok(earlier)
    }

    /// Waits until it has answered, at most this long.
    pub async fn listen(&mut self, longest: Duration) -> Answer {
        let debugger = debugger_of(&self.command);
        let latest = Instant::now() + longest;
        let state = loop {
            let printed = self.printed.borrow_and_update().after(self.read);
            let answered = has_answered(debugger, &printed);
            let until = if answered {
                latest.min(Instant::now() + QUIET)
            } else {
                latest
            };
            match timeout_at(until, self.printed.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => break State::Ended,
                Err(_) if answered => break State::Ready,
                Err(_) => break State::Working,
            }
        };
        Answer {
            text: self.take(),
            state,
        }
    }

    fn take(&mut self) -> String {
        let printed = self.printed.borrow_and_update();
        let new = printed.after(self.read);
        self.read = printed.total();
        new
    }
}

/// Why a job that did not get anywhere ended.
async fn outcome_of(job: JobId, jobs: &dyn Jobs) -> ToolOutcome {
    // It ends by itself. This waits until its outcome is known.
    jobs.stop(job).await.ok();
    match jobs.status(job).await {
        Ok(JobStatus::Finished(outcome)) => outcome,
        Ok(JobStatus::Running { .. }) | Err(_) => ToolOutcome::Stopped { facts: Vec::new() },
    }
}

/// The debugger as background work.
struct OpenDebugger {
    command: Command,
    commands: Arc<dyn Commands>,
    talk: Talk,
}

#[async_trait]
impl JobWork for OpenDebugger {
    /// The output is not repeated here, because the model has read it.
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        let name = self.command.in_one_line();
        match self.commands.talk(self.command, self.talk, scope).await {
            Ok(result) => ToolOutcome::Done {
                text: "The debugger is closed.".into(),
                facts: vec![Fact::CommandRan {
                    command: name,
                    exit: match result.end {
                        CommandEnd::Exited(code) => Some(code),
                        CommandEnd::Killed | CommandEnd::TookTooLong | CommandEnd::WentQuiet => {
                            None
                        }
                    },
                }],
            },
            Err(error) => did_not_run(error),
        }
    }
}
