//! Notices what commands change.

use std::sync::Arc;

use async_trait::async_trait;

use super::Attempt;
use crate::{
    protocol::{Command, RunScope},
    tools::{CommandError, CommandResult, Commands, Talk},
};

/// Looks at the workspace before and after every command. Stands directly in front of the real commands, behind
/// [`AskingCommands`](crate::tools::AskingCommands), so that waiting for the user does not count as running.
pub struct RecordingCommands {
    real: Arc<dyn Commands>,
    attempt: Attempt,
}

impl RecordingCommands {
    /// Records what these commands change in this attempt.
    pub fn new(real: Arc<dyn Commands>, attempt: Attempt) -> Self {
        Self { real, attempt }
    }
}

#[async_trait]
impl Commands for RecordingCommands {
    async fn run(&self, command: Command, scope: &RunScope) -> Result<CommandResult, CommandError> {
        let running = self.attempt.command_starts().await;
        let result = self.real.run(command, scope).await;
        drop(running);
        self.attempt.look().await;
        result
    }

    async fn talk(
        &self,
        command: Command,
        talk: Talk,
        scope: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        let running = self.attempt.command_starts().await;
        let result = self.real.talk(command, talk, scope).await;
        drop(running);
        self.attempt.look().await;
        result
    }
}
