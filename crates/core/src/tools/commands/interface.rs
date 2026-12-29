//! Commands on the user's computer, as tools see them.

use async_trait::async_trait;

use super::Talk;
use crate::protocol::{Command, Reason, RunScope};

/// Runs commands.
///
/// Every implementation must:
/// - stop the command and everything it started when the run is cancelled or a limit is reached, and give it a moment
///   to clean up first;
/// - send output to `scope.live` while it arrives;
/// - limit how much output is kept, and say how much was cut;
/// - let builds and tests of the same project take turns, because they share its build folder.
///
/// Implementations: `LocalCommands`, `AskingCommands` around them, and recorded results for tests. Tools always
/// receive `AskingCommands`.
#[async_trait]
pub trait Commands: Send + Sync {
    /// Runs a command until it ends.
    async fn run(&self, command: Command, scope: &RunScope) -> Result<CommandResult, CommandError>;

    /// Runs a program that gets lines while it runs, until it ends. The same rules apply. A line for a program that is not
    /// one of the [`Debugger`](super::Debugger)s needs the user's approval, because it could be a shell.
    async fn talk(
        &self,
        command: Command,
        _: Talk,
        _: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        let why = format!("{} cannot be kept open here", command.program);
        Err(CommandError::DidNotStart(why))
    }
}

/// A command that ended. An exit code other than 0 is a result, not an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    /// How it ended.
    pub end: CommandEnd,
    /// The end of what it printed, errors included, in the order it arrived.
    pub output: String,
    /// How many bytes were left out before `output`.
    pub cut: usize,
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEnd {
    /// By itself, with this exit code.
    Exited(i32),
    /// Something outside stopped it.
    Killed,
    /// It took longer than its limit.
    TookTooLong,
    /// It printed nothing for too long.
    WentQuiet,
}

/// A command did not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// The pass or the user refused it. The tool must not try another way.
    #[error("the command was refused")]
    Refused(Option<Reason>),
    /// It could not start.
    #[error("the command could not start: {0}")]
    DidNotStart(String),
    /// The run was cancelled.
    #[error("cancelled")]
    Cancelled,
}
