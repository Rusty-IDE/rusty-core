//! The tool that starts an app and tries it.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use tokio::time::sleep;

use super::{
    apps::{failed, App, Apps, NewApp},
    requests::{client, AppRequest, Reply},
};
use crate::{
    protocol::{
        Access, AppTriedBy, Command, Fact, Jobs, RunScope, Timeout, ToolName, ToolOutcome,
        ToolProblem, WorkspacePath,
    },
    tools::{built_in::running::KeptOutputs, Commands, ToolAbout, TypedTool},
};

/// How long to wait until it is ready when the model does not say. Many servers are compiled first.
const USUAL_WAIT: Duration = Duration::from_secs(120);

/// The longest wait.
const LONGEST_WAIT: Duration = Duration::from_secs(10 * 60);

/// How long the app has to print what went wrong with a request.
const REACTION: Duration = Duration::from_millis(300);

/// Starts an app, and sends it requests.
pub struct RunApp {
    apps: Arc<Apps>,
    outputs: Arc<KeptOutputs>,
}

/// What to start, and what to try.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppArguments {
    /// How to start it. Leave it out to try an app that runs already.
    start: Option<StartApp>,
    /// Which app, when several run. The last one when left out.
    job: Option<u32>,
    /// Requests to send one after the other, once it is ready.
    #[serde(default)]
    requests: Vec<AppRequest>,
}

/// How an app is started.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartApp {
    /// The program alone, such as `npm` or `./mvnw`.
    program: String,
    /// Its arguments, one by one.
    #[serde(default)]
    arguments: Vec<String>,
    /// The folder to run it in, relative to the workspace.
    #[serde(default)]
    folder: WorkspacePath,
    /// The port it listens on, as its configuration says. Needed for requests. Nothing else may use it.
    port: Option<u16>,
    /// What it prints when it is ready, for an app without a port.
    ready_text: Option<String>,
    /// How long it may take until it is ready. 120 when left out, and at most 600.
    wait_seconds: Option<u64>,
}

impl From<StartApp> for NewApp {
    fn from(start: StartApp) -> Self {
        let longest = start.wait_seconds.map_or(USUAL_WAIT, Duration::from_secs);
        Self {
            command: Command {
                program: start.program,
                arguments: start.arguments,
                folder: start.folder,
                limits: None,
            },
            port: start.port,
            ready_text: start.ready_text,
            longest: longest.min(LONGEST_WAIT),
        }
    }
}

impl RunApp {
    /// Starts apps with these commands, as these jobs.
    pub fn new(
        commands: Arc<dyn Commands>,
        outputs: Arc<KeptOutputs>,
        jobs: Arc<dyn Jobs>,
    ) -> Self {
        Self {
            apps: Arc::new(Apps::new(commands, outputs.clone(), jobs)),
            outputs,
        }
    }

    /// The apps it started.
    pub fn apps(&self) -> Arc<Apps> {
        self.apps.clone()
    }

    async fn try_out(
        &self,
        arguments: AppArguments,
        scope: &RunScope,
    ) -> Result<(String, Vec<Fact>), ToolOutcome> {
        let requests = arguments.requests;
        let (app, before) = match arguments.start {
            Some(start) if start.port.is_none() && !requests.is_empty() => {
                return Err(bad("Requests need the port of the app. Give it in start."));
            }
            Some(start) => (self.apps.start(start.into(), scope).await?, 0),
            None if requests.is_empty() => {
                return Err(bad("Say what to start, or which requests to send."));
            }
            None => {
                let app = self.apps.running(arguments.job);
                let app = app.ok_or_else(|| bad("No such app runs. Start it with start."))?;
                let before = self.apps.total(&app).await;
                (app, before)
            }
        };
        let mut told = vec![format!(
            "The app runs as job {}: {}",
            app.job.0,
            app.command.in_one_line()
        )];
        let replies = self.send(&requests, &app, scope).await?;
        let facts = what_it_shows(&replies);
        told.extend(replies.into_iter().map(|reply| reply.text));
        let printed = self.apps.printed(&app, before, scope).await;
        told.push(format!("It printed meanwhile:\n{printed}"));
        Ok((told.join("\n\n"), facts))
    }

    /// The answers, in order.
    async fn send(
        &self,
        requests: &[AppRequest],
        app: &App,
        scope: &RunScope,
    ) -> Result<Vec<Reply>, ToolOutcome> {
        let mut answers = Vec::new();
        if requests.is_empty() {
            return Ok(answers);
        }
        let port = app.port.ok_or_else(|| {
            bad("The app was started without a port. Start it again and give the port it uses.")
        })?;
        let client = client().map_err(|why| failed(ToolProblem::WorkFailed, why))?;
        for request in requests {
            let answer = tokio::select! {
                answer = request.send(&client, port, &self.outputs, scope) => answer,
                () = scope.cancel.cancelled() => return Err(ToolOutcome::Stopped { facts: Vec::new() }),
            };
            answers.push(answer);
        }
        sleep(REACTION).await;
        Ok(answers)
    }
}

/// Trying the app counts only when it answered every request as it should.
fn what_it_shows(replies: &[Reply]) -> Vec<Fact> {
    let works = !replies.is_empty() && replies.iter().all(|reply| reply.app_works);
    let tried = Fact::AppTried {
        by: AppTriedBy::Requests,
    };
    works.then_some(tried).into_iter().collect()
}

fn bad(text: &str) -> ToolOutcome {
    failed(ToolProblem::BadArguments, text.into())
}

#[async_trait]
impl TypedTool for RunApp {
    type Arguments = AppArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("run_app".into()),
            description: "Starts the app you work on, waits until it is ready, sends it HTTP requests, and returns the \
                          answers and what the app printed meanwhile, such as errors. Use it to see that a change really \
                          works. It goes on as a background job, so send more requests without start. After a change of \
                          the code, give start again: the old one is stopped first. All stop when your work ends."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: AppArguments, scope: &RunScope) -> ToolOutcome {
        match self.try_out(arguments, scope).await {
            Ok((text, facts)) => ToolOutcome::Done { text, facts },
            Err(why) => why,
        }
    }
}
