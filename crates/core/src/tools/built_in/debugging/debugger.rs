//! The tool that opens a debugger and types lines into it.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use tokio::sync::Mutex;

use super::{
    known::commands_of,
    session::{Answer, Session, State},
};
use crate::{
    protocol::{
        Access, Command, Jobs, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath,
    },
    tools::{
        built_in::running::{did_not_run, shown_text, KeptOutputs},
        debugger_of, Commands, ToolAbout, TypedTool,
    },
};

/// How long to wait for an answer when the model does not say.
const USUAL_WAIT: Duration = Duration::from_secs(10);

/// The longest it may wait. It can ask again.
const LONGEST_WAIT: Duration = Duration::from_secs(5 * 60);

/// Keeps one debugger open for the run.
pub struct DebuggerTool {
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    jobs: Arc<dyn Jobs>,
    session: Mutex<Option<Session>>,
}

/// What to do. The parts happen in this order.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DebuggerArguments {
    /// Open this debugger. Only one can be open.
    open: Option<Program>,
    /// Lines to type, one after another. Each waits for the answer to the one before. Leave out everything to only wait for
    /// more output.
    #[serde(default)]
    say: Vec<String>,
    /// How long to wait for each answer: 10 when left out and at most 300. Say more when the program needs time to reach a
    /// breakpoint.
    wait_seconds: Option<u64>,
    /// Close the debugger. A program it started ends with it.
    #[serde(default)]
    close: bool,
}

/// How to start the debugger.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Program {
    /// The program alone, such as `jdb`, `node` or `python3`.
    program: String,
    /// Its arguments, one by one.
    #[serde(default)]
    arguments: Vec<String>,
    /// The folder to run it in, relative to the workspace. Leave it out for the workspace itself.
    #[serde(default)]
    folder: WorkspacePath,
}

impl DebuggerTool {
    /// Starts debuggers with these commands, as background jobs.
    pub fn new(
        commands: Arc<dyn Commands>,
        outputs: Arc<KeptOutputs>,
        jobs: Arc<dyn Jobs>,
    ) -> Self {
        Self {
            commands,
            outputs,
            jobs,
            session: Mutex::default(),
        }
    }

    /// Does all parts. `text` collects what the model reads, also of what came before a problem.
    async fn work(
        &self,
        arguments: DebuggerArguments,
        text: &mut String,
        scope: &RunScope,
    ) -> Result<(), ToolOutcome> {
        let wait = arguments.wait_seconds.map(Duration::from_secs);
        let wait = wait.unwrap_or(USUAL_WAIT).min(LONGEST_WAIT);
        let only_wait = arguments.say.is_empty() && !arguments.close;
        let mut open = self.session.lock().await;
        if let Some(program) = arguments.open {
            if let Some(session) = &*open {
                return Err(wrong(&format!(
                    "{} is open already. Go on with it, or close it first.",
                    session.command.in_one_line()
                )));
            }
            *open = Some(self.start(program, text, scope).await?);
        }
        let Some(session) = &mut *open else {
            return Err(wrong(
                "No debugger is open. Say with open which one to start.",
            ));
        };
        let mut state = State::Ready;
        if only_wait || session.is_new() {
            state = self.listen(session, wait, text, scope).await;
        }
        let mut lines = arguments.say.iter();
        while state == State::Ready {
            let Some(line) = lines.next() else { break };
            let earlier = session.say(line).await.map_err(did_not_run)?;
            *text += &self.shown(session, &earlier, scope);
            *text += &format!("<< {line}\n");
            state = self.listen(session, wait, text, scope).await;
        }
        *text += &what_now(state, lines.as_slice());
        if arguments.close || state == State::Ended {
            // It fails only for an unknown job.
            self.jobs.stop(session.job).await.ok();
            *open = None;
        }
        Ok(())
    }

    async fn start(
        &self,
        program: Program,
        text: &mut String,
        scope: &RunScope,
    ) -> Result<Session, ToolOutcome> {
        let command = Command {
            program: program.program,
            arguments: program.arguments,
            folder: program.folder,
            limits: None,
        };
        if let Some(debugger) = debugger_of(&command) {
            *text += &format!("[{}]\n", commands_of(debugger));
        }
        Session::open(command, self.commands.clone(), self.jobs.as_ref(), scope).await
    }

    async fn listen(
        &self,
        session: &mut Session,
        wait: Duration,
        text: &mut String,
        scope: &RunScope,
    ) -> State {
        let Answer { text: new, state } = session.listen(wait).await;
        *text += &self.shown(session, &new, scope);
        state
    }

    fn shown(&self, session: &Session, new: &str, scope: &RunScope) -> String {
        match shown_text(&session.command, new, &self.outputs, scope) {
            shown if shown.is_empty() => shown,
            shown => format!("{shown}\n"),
        }
    }
}

#[async_trait]
impl TypedTool for DebuggerTool {
    type Arguments = DebuggerArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("debugger".into()),
            description: "Opens a text debugger, types lines into it and returns its answers, to stop a program where it \
                          goes wrong and look at its values. It stays open between calls. Java: jdb with -attach 5005, \
                          or -classpath and the main class. Node: node with inspect and the file. Python: python3 with -m \
                          pdb and the file. Go: dlv with debug or test. Native: gdb or lldb. When it is open you are \
                          shown its commands. Send several lines in one call when you know what comes next."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            // It may wait for the user. Every answer has a limit of its own.
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: DebuggerArguments, scope: &RunScope) -> ToolOutcome {
        let mut text = String::new();
        let worked = tokio::select! {
            () = scope.cancel.cancelled() => return ToolOutcome::Stopped { facts: Vec::new() },
            worked = self.work(arguments, &mut text, scope) => worked,
        };
        match worked {
            Ok(()) => ToolOutcome::Done {
                text: text.trim_end().into(),
                facts: Vec::new(),
            },
            Err(ToolOutcome::Failed {
                problem,
                text: why,
                facts,
            }) => ToolOutcome::Failed {
                problem,
                text: text + &why,
                facts,
            },
            Err(other) => other,
        }
    }
}

/// What the model has to know about the state, and which lines were not typed.
fn what_now(state: State, left: &[String]) -> String {
    let state = match state {
        State::Ready => return String::new(),
        State::Working => {
            "[No complete answer yet: the program probably runs and has not stopped. Do what makes it reach the \
             breakpoint, or call this again to wait longer.]"
        }
        State::Ended => "[The debugger has ended.]",
    };
    if left.is_empty() {
        return state.into();
    }
    format!("{state}\n[Not typed: {}]", left.join(" | "))
}

fn wrong(text: &str) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::BadArguments,
        text: text.into(),
        facts: Vec::new(),
    }
}
