//! Runs commands on this computer.

use std::{ffi::OsString, path::PathBuf, process::Stdio};

use async_trait::async_trait;
use tokio::{
    process::{Child, Command as Process},
    sync::watch,
};

use super::{
    build_turns::{project_of, BuildTurns},
    known_programs::SHARE_BUILD_FOLDER,
    risk::program_name,
    running_command::run_to_end,
    talk::type_into,
    CommandError, CommandResult, Commands, Printed, Talk,
};
use crate::protocol::{Command, RunScope};

/// The real [`Commands`]. An app makes one for each workspace and all its runs share it, so that their builds take
/// turns.
pub struct LocalCommands {
    workspace: PathBuf,
    search_path: Option<OsString>,
    turns: BuildTurns,
}

impl LocalCommands {
    /// `search_path` is where programs are looked for, as `PATH` is in the user's terminal. An app that was not started
    /// from a terminal has a shorter one and would not find `npm`. `None` takes the app's own.
    pub fn new(workspace: PathBuf, search_path: Option<OsString>) -> Self {
        Self {
            workspace,
            search_path,
            turns: BuildTurns::default(),
        }
    }

    /// Where programs are looked for, as [`new`](Self::new) got it.
    pub(crate) fn search_path(&self) -> Option<OsString> {
        self.search_path.clone()
    }

    /// A program that is not started yet. It would work in the workspace, and is looked for as in the user's terminal.
    pub(crate) fn program(&self, program: &str, arguments: &[String]) -> Process {
        let mut process = Process::new(program);
        process.args(arguments).current_dir(&self.workspace);
        if let Some(path) = &self.search_path {
            process.env("PATH", path);
        }
        process
    }

    /// Starts the program in a group of its own, so that everything it starts can be stopped with it.
    fn start(&self, command: &Command, input: Stdio) -> Result<Child, CommandError> {
        let mut process = self.program(&command.program, &command.arguments);
        process
            .current_dir(self.workspace.join(command.folder.as_str()))
            .stdin(input)
            // Python would keep its output to itself until there is much of it.
            .env("PYTHONUNBUFFERED", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        process.process_group(0);
        process.spawn().map_err(|error| {
            CommandError::DidNotStart(format!(
                "{} in {}: {error}",
                command.program,
                command.folder.as_str()
            ))
        })
    }
}

#[async_trait]
impl Commands for LocalCommands {
    async fn run(&self, command: Command, scope: &RunScope) -> Result<CommandResult, CommandError> {
        let shares_folder = SHARE_BUILD_FOLDER.contains(&program_name(&command).as_str());
        let _turn = if shares_folder && command.limits.is_some() {
            let folder = self.workspace.join(command.folder.as_str());
            let project = project_of(&folder, &self.workspace);
            Some(self.turns.take(project, scope).await?)
        } else {
            None
        };
        let child = self.start(&command, Stdio::null())?;
        let output = watch::Sender::new(Printed::default());
        run_to_end(child, command.limits, &output, scope).await
    }

    /// It takes no turn, because one that stays open for hours would hold up every check.
    async fn talk(
        &self,
        command: Command,
        talk: Talk,
        scope: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        let mut child = self.start(&command, Stdio::piped())?;
        let typing = type_into(child.stdin.take(), talk.lines);
        tokio::select! {
            result = run_to_end(child, command.limits, &talk.printed, scope) => result,
            never = typing => match never {},
        }
    }
}
