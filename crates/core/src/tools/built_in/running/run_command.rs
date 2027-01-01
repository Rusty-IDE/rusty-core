//! The tool that runs a program.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    answered_command::AnsweredCommand, open_command::OpenCommand, start_job::start_job, KeptOutputs,
};
use crate::{
    protocol::{
        Access, Command, CommandLimits, Job, JobKind, Jobs, RunScope, Timeout, ToolName,
        ToolOutcome, ToolProblem, WorkspacePath,
    },
    tools::{Commands, ToolAbout, TypedTool},
};

/// How long a command may take when the model does not say.
const USUAL: Duration = Duration::from_secs(5 * 60);

/// The longest it may take while the model waits.
const LONGEST: Duration = Duration::from_secs(30 * 60);

/// The longest it may take in the background, and how long it may when the model does not say.
const LONGEST_IN_BACKGROUND: Duration = Duration::from_secs(60 * 60);

/// How long it may print nothing. Builds that print only errors are silent for minutes.
const QUIET: Duration = Duration::from_secs(10 * 60);

/// Runs a command.
pub struct RunCommand {
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    jobs: Arc<dyn Jobs>,
}

/// What to run.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandArguments {
    /// The program alone, such as `cargo` or `./mvnw`.
    program: String,
    /// Its arguments, one by one, exactly as the program receives them.
    #[serde(default)]
    arguments: Vec<String>,
    /// The folder to run it in, relative to the workspace. Leave it out for the workspace itself.
    #[serde(default)]
    folder: WorkspacePath,
    /// When to stop it. 300 when left out and at most 1800, or 3600 for both in the background. No limit for one that goes on,
    /// unless you set it.
    time_limit_seconds: Option<u64>,
    /// Run it in the background and go on at once, for something slow or a server. Leave it out to wait for the result.
    background: Option<JobKind>,
    /// Only in the background: the program asks something, and you will answer with background_job. Leave it out otherwise,
    /// because some programs wait for input as long as there could be more.
    #[serde(default)]
    takes_input: bool,
}

impl CommandArguments {
    fn limits(&self) -> Option<CommandLimits> {
        let (usual, longest) = match self.background {
            None => (USUAL, LONGEST),
            Some(JobKind::Ends) => (LONGEST_IN_BACKGROUND, LONGEST_IN_BACKGROUND),
            Some(JobKind::UntilStopped) => return None,
            // Hours of silence are normal for some of them.
            Some(JobKind::GoesOn) => {
                return self.time_limit_seconds.map(|seconds| CommandLimits {
                    total: Duration::from_secs(seconds),
                    quiet: None,
                })
            }
        };
        let total = self.time_limit_seconds.map_or(usual, Duration::from_secs);
        Some(CommandLimits {
            total: total.min(longest),
            quiet: Some(QUIET),
        })
    }
}

impl RunCommand {
    /// Runs these commands, keeps long output, and starts background work as jobs.
    pub fn new(
        commands: Arc<dyn Commands>,
        outputs: Arc<KeptOutputs>,
        jobs: Arc<dyn Jobs>,
    ) -> Self {
        Self {
            commands,
            outputs,
            jobs,
        }
    }
}

#[async_trait]
impl TypedTool for RunCommand {
    type Arguments = CommandArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("run_command".into()),
            description: "Runs a program on the user's computer, such as a build, a test, git or a package manager, and \
                          returns its exit code and what it printed. An exit code other than 0 is an answer to act on. \
                          There is no shell, so pipes, && and wildcards do not work. Long output is shortened: progress \
                          and passing tests are left out, and read_output has the rest. Work of many minutes or hours belongs in the background. Use the file tools to read, find and change files."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: CommandArguments, scope: &RunScope) -> ToolOutcome {
        let limits = arguments.limits();
        let (background, takes_input) = (arguments.background, arguments.takes_input);
        let command = AnsweredCommand {
            command: Command {
                program: arguments.program,
                arguments: arguments.arguments,
                folder: arguments.folder,
                limits,
            },
            commands: self.commands.clone(),
            outputs: self.outputs.clone(),
        };
        match background {
            None if takes_input => ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: "takes_input only works together with background.".into(),
                facts: Vec::new(),
            },
            None => command.answer(scope).await,
            Some(kind) if takes_input || kind == JobKind::GoesOn => {
                let open = OpenCommand {
                    command,
                    kind,
                    takes_input,
                };
                open.start(self.jobs.as_ref(), scope).await
            }
            Some(kind) => {
                let job = Job {
                    label: command.name(),
                    kind,
                    work: Box::new(command),
                    input: None,
                };
                start_job(self.jobs.as_ref(), job, scope)
            }
        }
    }
}
