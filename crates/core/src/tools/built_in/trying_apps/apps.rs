//! The apps of one run.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use crate::{
    protocol::{Command, JobId, JobKind, JobStatus, Jobs, RunScope, ToolOutcome, ToolProblem},
    tools::{
        built_in::running::{
            accepts, after, shown_text, AnsweredCommand, Awaited, KeptOutputs, OpenCommand, Waited,
        },
        Commands,
    },
};

/// How long an app without a port or text has to show that it does not end at once.
const FIRST_MOMENTS: Duration = Duration::from_secs(5);

/// An app that was started.
#[derive(Clone)]
pub struct App {
    pub job: JobId,
    pub command: Command,
    /// Where it can be reached. No other program was there before it started.
    pub port: Option<u16>,
    /// The number of its first process, as far as the system tells.
    pub process: Option<u32>,
}

/// How an app is started, and how one sees that it is ready.
pub struct NewApp {
    pub command: Command,
    pub port: Option<u16>,
    pub ready_text: Option<String>,
    pub longest: Duration,
}

/// Starts apps and remembers them.
pub struct Apps {
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    jobs: Arc<dyn Jobs>,
    started: Mutex<Vec<App>>,
}

impl Apps {
    pub fn new(
        commands: Arc<dyn Commands>,
        outputs: Arc<KeptOutputs>,
        jobs: Arc<dyn Jobs>,
    ) -> Self {
        Self {
            commands,
            outputs,
            jobs,
            started: Mutex::default(),
        }
    }

    /// Starts an app and waits until it is ready. One that runs already from the same command is stopped first, because its
    /// code is old.
    pub async fn start(&self, new: NewApp, scope: &RunScope) -> Result<App, ToolOutcome> {
        for app in self.started() {
            if app.command == new.command {
                self.jobs.stop(app.job).await.ok();
            }
        }
        if let Some(port) = new.port {
            if accepts(port).await {
                return Err(failed(
                    ToolProblem::BadArguments,
                    format!("Another program uses port {port} already, so the app was not started. Use another port."),
                ));
            }
        }
        let open = OpenCommand {
            command: AnsweredCommand {
                command: new.command.clone(),
                commands: self.commands.clone(),
                outputs: self.outputs.clone(),
            },
            kind: JobKind::UntilStopped,
            takes_input: false,
        };
        let opened = open.open(self.jobs.as_ref(), scope).await?;
        let app = App {
            job: opened.info.job,
            process: opened.process,
            command: new.command.clone(),
            port: new.port,
        };
        self.lock().push(app.clone());
        self.wait(&app, new, scope).await?;
        Ok(app)
    }

    async fn wait(&self, app: &App, new: NewApp, scope: &RunScope) -> Result<(), ToolOutcome> {
        let shows_it = new.port.is_some() || new.ready_text.is_some();
        let awaited = Awaited {
            text: new.ready_text,
            printed_before: 0,
            port: new.port,
            longest: if shows_it { new.longest } else { FIRST_MOMENTS },
        };
        let number = app.job.0;
        match awaited.wait(app.job, self.jobs.as_ref(), scope).await {
            Ok(Waited::Printed(_) | Waited::Reached(_)) => Ok(()),
            Ok(Waited::TooLong(_)) if !shows_it => Ok(()),
            Ok(Waited::TooLong(time)) => Err(failed(
                ToolProblem::TimedOut,
                format!(
                    "The app runs as job {number}, but was not ready after {} seconds. It printed:\n{}",
                    time.as_secs(),
                    self.printed(app, 0, scope).await
                ),
            )),
            Ok(Waited::Cancelled) => Err(ToolOutcome::Stopped { facts: Vec::new() }),
            Ok(Waited::Ended) | Err(_) => Err(failed(
                ToolProblem::WorkFailed,
                format!("The app ended before it was ready. What it printed follows as the result of job {number}."),
            )),
        }
    }

    /// The app with this job, or the last one, if it still runs.
    pub fn running(&self, job: Option<u32>) -> Option<App> {
        let running: Vec<_> = self.jobs.running().iter().map(|info| info.job).collect();
        let mut started = self.started().into_iter().rev();
        started.find(|app| running.contains(&app.job) && job.is_none_or(|job| job == app.job.0))
    }

    /// Whether an app of this run has this port.
    pub fn has_port(&self, port: u16) -> bool {
        let running: Vec<_> = self.jobs.running().iter().map(|info| info.job).collect();
        let mut started = self.started().into_iter();
        started.any(|app| app.port == Some(port) && running.contains(&app.job))
    }

    /// How many bytes it printed so far.
    pub async fn total(&self, app: &App) -> usize {
        match self.jobs.status(app.job).await {
            Ok(JobStatus::Running { printed, .. }) => printed,
            Ok(JobStatus::Finished(_)) | Err(_) => 0,
        }
    }

    /// What it printed after so many bytes, for the model.
    pub async fn printed(&self, app: &App, before: usize, scope: &RunScope) -> String {
        match self.jobs.status(app.job).await {
            Ok(JobStatus::Running { output, printed }) => {
                let new = after(&output, printed, before);
                let shown = shown_text(&app.command, new, &self.outputs, scope);
                if shown.is_empty() {
                    "nothing".into()
                } else {
                    shown
                }
            }
            Ok(JobStatus::Finished(_)) | Err(_) => {
                format!(
                    "The app has ended. The result of job {} follows.",
                    app.job.0
                )
            }
        }
    }

    fn started(&self) -> Vec<App> {
        self.lock().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<App>> {
        self.started.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn failed(problem: ToolProblem, text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}
