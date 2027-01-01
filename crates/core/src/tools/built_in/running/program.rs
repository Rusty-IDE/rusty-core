//! A program, as the model names it.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::protocol::{Command, CommandLimits, WorkspacePath};

/// How to start a program.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Program {
    /// The program alone, such as `cargo`, `python3` or `./mvnw`. There is no shell.
    pub program: String,
    /// Its arguments, one by one.
    #[serde(default)]
    pub arguments: Vec<String>,
    /// The folder to run it in, relative to the workspace. Leave it out for the workspace itself.
    #[serde(default)]
    pub folder: WorkspacePath,
}

impl Program {
    /// The command that starts it.
    pub fn command(self, limits: Option<CommandLimits>) -> Command {
        Command {
            program: self.program,
            arguments: self.arguments,
            folder: self.folder,
            limits,
        }
    }
}
