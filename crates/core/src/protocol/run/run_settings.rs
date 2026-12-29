//! What a request can set for its run.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::protocol::Cost;

/// How much a run may really do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// Do the work.
    #[default]
    Execute,
    /// Look and propose. The only thing it may write is a plan document.
    Plan,
    /// Change files in memory only. The user decides later what to keep. Commands are refused, because they
    /// would use the real files, and so are MCP tools that may write. A tool that only edits, or can work without
    /// commands, is allowed.
    Virtual,
}

/// When a run must stop. `None` means no limit.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Limits {
    /// How often the model may be asked.
    pub turns: Option<u32>,
    /// How many tools may be called.
    pub tool_calls: Option<u32>,
    /// How long the run may take. Waiting for the user and being paused do not count.
    pub time: Option<Duration>,
    /// What the run may cost, its sub-agents included.
    pub cost: Option<Cost>,
}

/// What to do when the model's input contains a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SecretPolicy {
    /// Do not look.
    Off,
    /// Send it and tell the user.
    Warn,
    /// Send it with the secret hidden.
    #[default]
    Mask,
    /// Do not send it.
    Block,
}
