//! What a tool is, and what a call to it carries.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::protocol::{CallId, Fact, Picture, RunScope, ToolName};

/// Something the model can do.
///
/// Every implementation must:
/// - declare every kind of access it needs or can use;
/// - report every file it read or changed as a fact, even after a failure or a stop;
/// - change files in one `Files::change` call, so that a failed tool changes none;
/// - write failure text that tells the model what to do next;
/// - start commands only through the `Commands` it was given, and never look for another way when one is refused.
///
/// It must not check permissions. [`ToolRunner`](crate::protocol::ToolRunner) does that for the call, and `Commands` for each
/// command.
#[async_trait]
pub trait Tool: Send + Sync {
    /// Describes the tool. The same for its whole life.
    fn spec(&self) -> &ToolSpec;

    /// What is wrong with these arguments, for the model. Has no I/O: it says whether they have the right form, not
    /// whether a file exists. A tool that checks them itself while it runs answers `Ok`.
    fn check(&self, arguments: &serde_json::Value) -> Result<(), String>;

    /// Does the work. When `scope` is cancelled it ends soon and reports what it did, or it is cut off.
    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome;
}

/// What a tool can touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Access {
    /// Read files of the workspace.
    ReadFiles,
    /// Create, change or delete files.
    WriteFiles,
    /// Run commands, which can do anything the user can.
    RunCommands,
    /// Reach other computers.
    Network,
    /// Ask the user.
    AskUser,
    /// Start sub-agents.
    StartAgents,
    /// Save a plan document in the plans folder. Allowed in plan mode, where `WriteFiles` is not.
    SavePlan,
    /// Keep notes about the chat itself, such as the task list. Touches nothing outside it.
    KeepNotes,
}

/// Describes a tool to the model and to the gatekeeper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    /// The name the model uses.
    pub name: ToolName,
    /// What it does and when to use it, for the model.
    pub description: String,
    /// The JSON Schema of its arguments.
    pub arguments: serde_json::Value,
    /// Every kind of access it cannot work without. A tool that lists none is refused.
    pub access: Vec<Access>,
    /// Access it can use but also works without. A tool that lacks it must say in its result what it left out.
    pub extra_access: Vec<Access>,
    /// How long a call may take.
    pub timeout: Timeout,
    /// Names it had before. They still work.
    pub old_names: Vec<ToolName>,
}

impl ToolSpec {
    /// Whether this is its name, now or before.
    pub fn is_called(&self, name: &ToolName) -> bool {
        self.name == *name || self.old_names.contains(name)
    }
}

/// How long a tool call may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Timeout {
    /// Tell it to stop after this time.
    After(Duration),
    /// Only cancelling stops it. For work that waits for a person or limits itself, as every tool that runs commands
    /// does through `CommandLimits`.
    None,
}

/// A tool call that passed every check and may run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// The call.
    pub call: CallId,
    /// The tool, under its current name.
    pub tool: ToolName,
    /// Arguments that the tool's `check` accepted.
    pub arguments: serde_json::Value,
}

/// How a tool call ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolOutcome {
    /// It did what was asked.
    Done {
        /// What the model reads.
        text: String,
        /// What happened.
        facts: Vec<Fact>,
    },
    /// It did not, or not completely.
    Failed {
        /// The kind of problem.
        problem: ToolProblem,
        /// What the model reads: what went wrong and what to do next.
        text: String,
        /// What happened before it failed.
        facts: Vec<Fact>,
    },
    /// It was cancelled.
    Stopped {
        /// What happened before it stopped.
        facts: Vec<Fact>,
    },
}

impl ToolOutcome {
    /// What happened, however it ended.
    pub fn facts(&self) -> &[Fact] {
        match self {
            Self::Done { facts, .. } | Self::Failed { facts, .. } | Self::Stopped { facts } => {
                facts
            }
        }
    }

    /// The pictures among what happened.
    pub fn pictures(&self) -> impl Iterator<Item = &Picture> {
        self.facts().iter().filter_map(|fact| {
            if let Fact::PictureTaken(picture) = fact {
                Some(picture)
            } else {
                None
            }
        })
    }

    /// Takes the pictures out. Everything else stays.
    pub fn take_pictures(&mut self) -> Vec<Picture> {
        let pictures = self.pictures().cloned().collect();
        self.facts_mut()
            .retain(|fact| !matches!(fact, Fact::PictureTaken(_)));
        pictures
    }

    /// What happened, to change it.
    pub fn facts_mut(&mut self) -> &mut Vec<Fact> {
        match self {
            Self::Done { facts, .. } | Self::Failed { facts, .. } | Self::Stopped { facts } => {
                facts
            }
        }
    }
}

/// Why a tool call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolProblem {
    /// It was refused before it ran.
    Refused,
    /// The arguments fit the schema but make no sense, such as a file that does not exist.
    BadArguments,
    /// A file changed since it was read.
    OutOfDate,
    /// It took too long.
    TimedOut,
    /// The work itself failed, such as a command with an error.
    WorkFailed,
    /// It was cut off, by the app closing or because it did not stop when told. Nobody knows how far it got.
    Interrupted,
    /// The tool is broken.
    Internal,
}
