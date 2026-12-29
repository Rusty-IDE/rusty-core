//! A command to run, and how much harm it could do.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::protocol::WorkspacePath;

/// A program to start, with its arguments kept apart.
///
/// It is not shell text, because `a && b` or a `$(...)` could hide a second command from the rules and the user.
/// A shell can still be started as a program; it is then rated as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    /// The program.
    pub program: String,
    /// Its arguments, exactly as the program receives them.
    pub arguments: Vec<String>,
    /// The folder to run it in.
    pub folder: WorkspacePath,
    /// When to stop it. `None` for a program that runs until it is stopped, such as a server. Such a one does not take
    /// turns with builds, because it would never give its turn back.
    pub limits: Option<CommandLimits>,
}

impl Command {
    /// The program and its arguments in one line, for people and models.
    pub fn in_one_line(&self) -> String {
        let words = std::iter::once(&self.program).chain(&self.arguments);
        words.map(String::as_str).collect::<Vec<_>>().join(" ")
    }
}

/// When a command is stopped. Waiting for the user or for another build does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandLimits {
    /// The longest it may take.
    pub total: Duration,
    /// The longest it may print nothing. A large test run takes long but keeps printing; one that hangs goes
    /// quiet. `None` when silence is normal.
    pub quiet: Option<Duration>,
}

/// How much harm an action could do. For the user's decision; it is a guess and no protection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Risk {
    /// Looks, builds or tests.
    Normal,
    /// Changes something, or runs code we cannot see into.
    Elevated,
    /// Can delete, publish or change something outside the project.
    Destructive,
}
