//! The three tools with commands that end as a test says.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{
    protocol::{
        CallDecision, CallId, Command, JobResult, Ruling, RunScope, Tool, ToolArguments,
        ToolCallRequest, ToolName, ToolOutcome, ToolRule, ToolRunner,
    },
    test_support::run_scope,
    tools::{
        built_in::{
            built_in_tools::command_tools,
            running::{KeptOutputs, ReadOutput},
        },
        BackgroundJobs, CommandEnd, CommandError, CommandResult, Commands, Toolbox, Typed,
    },
};

type Ending = Result<CommandResult, CommandError>;

/// Ends every command the same way and keeps what it was given. Without an ending it runs until it is cancelled.
pub struct FakeCommands {
    ending: Option<Ending>,
    ran: Mutex<Vec<Command>>,
}

#[async_trait]
impl Commands for FakeCommands {
    async fn run(&self, command: Command, scope: &RunScope) -> Ending {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(command);
        match &self.ending {
            Some(ending) => ending.clone(),
            None => {
                scope.cancel.cancelled().await;
                Err(CommandError::Cancelled)
            }
        }
    }
}

/// A run with the three tools.
pub struct Bench {
    pub commands: Arc<FakeCommands>,
    pub scope: RunScope,
    pub ended: mpsc::Receiver<JobResult>,
    tools: Toolbox,
}

/// A command that printed this and ended well.
pub fn printed(output: &str) -> Ending {
    ended(CommandEnd::Exited(0), output)
}

pub fn ended(end: CommandEnd, output: &str) -> Ending {
    Ok(CommandResult {
        end,
        output: output.into(),
        cut: 0,
    })
}

pub fn bench(ending: Option<Ending>) -> Bench {
    bench_with(ending, &Arc::default())
}

/// A run that shares the kept outputs with other runs.
pub fn bench_with(ending: Option<Ending>, outputs: &Arc<KeptOutputs>) -> Bench {
    let scope = run_scope();
    let (sender, ended) = mpsc::channel(10);
    let commands = Arc::new(FakeCommands {
        ending,
        ran: Mutex::default(),
    });
    let real: Arc<dyn Commands> = commands.clone();
    let jobs = Arc::new(BackgroundJobs::new(
        scope.clone(),
        sender,
        Default::default(),
    ));
    let mut tools = command_tools(&real, outputs, &(jobs as _), None);
    let read_output: Arc<dyn Tool> = Arc::new(Typed::new(ReadOutput::new(outputs.clone(), None)));
    tools.push(read_output);
    let allowed = ["run_command", "background_job", "read_output"].map(|name| ToolRule {
        tool: ToolName(name.into()),
        ruling: Ruling::Allowed {
            without: Vec::new(),
        },
    });
    Bench {
        commands,
        scope,
        ended,
        tools: Toolbox::new(tools, &allowed).expect("the names differ"),
    }
}

impl Bench {
    /// Calls a tool. Arguments that are not accepted fail the test.
    pub async fn call(&self, name: &str, arguments: Value) -> ToolOutcome {
        let request = ToolCallRequest {
            call: CallId("call-1".into()),
            name: name.into(),
            arguments: ToolArguments::Json(arguments),
        };
        match self.tools.decide(&request, &[]) {
            CallDecision::Run(call) => self.tools.run(call, &self.scope).await,
            CallDecision::Refuse(refusal) => panic!("refused: {}", refusal.text),
        }
    }

    /// What the model reads, however the call ended.
    pub async fn read(&self, name: &str, arguments: Value) -> String {
        match self.call(name, arguments).await {
            ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
            ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
        }
    }

    /// The commands that ran.
    pub fn ran(&self) -> Vec<Command> {
        let ran = self.commands.ran.lock();
        ran.unwrap_or_else(PoisonError::into_inner).clone()
    }
}
