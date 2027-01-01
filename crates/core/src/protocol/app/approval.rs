//! Asking whether something may be done, and remembering the answer.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::protocol::{CallId, Command, Reason, Risk, RunScope, StepEnd, WorkspacePath};

/// Something that needs the user's agreement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalRequest {
    /// The tool call it belongs to. `None` for a finish check, which no tool started.
    pub call: Option<CallId>,
    /// What would be done.
    pub action: Action,
    /// How much harm it could do.
    pub risk: Risk,
    /// What "allow for session" would allow. `None` when it is not offered.
    pub grant: Option<Grant>,
}

/// What a tool wants to do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// Start this command.
    RunCommand(Command),
    /// Type this line into a program that runs already, and that could do anything with it.
    TypeLine {
        /// The program and its arguments.
        program: String,
        /// The line.
        line: String,
    },
    /// Open this page of a program on this computer that the run did not start, and use it as the user could.
    OpenPage {
        /// Its full address.
        address: String,
    },
    /// Take the user's real mouse and keyboard for a moment, to use the window of an app that the run started. Auto mode can never
    /// agree to it.
    UseMouse {
        /// The app.
        app: String,
        /// Why it cannot be done without them, in the words of the agent.
        why: String,
        /// What is done, one after another.
        steps: Vec<String>,
    },
    /// Change files in a way that may not be possible to undo. Holds only those files, not everything the call changes.
    ChangeFiles(Vec<FileRisk>),
    /// End a step of a workflow, whose author wants the user to look first. Auto mode can never agree to it.
    EndStep {
        /// What people call the workflow.
        workflow: String,
        /// The heading of the step.
        step: String,
        /// `Skipped` when the agent wants to leave it out.
        end: StepEnd,
        /// What the agent did, or why it wants to leave the step out, and the values it found.
        report: String,
    },
}

impl Action {
    /// Whether only the user can agree, and not Auto mode.
    pub fn is_for_the_user_alone(&self) -> bool {
        matches!(self, Self::EndStep { .. } | Self::UseMouse { .. })
    }
}

/// Why changing a file needs the user's agreement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRisk {
    /// The file.
    pub path: WorkspacePath,
    /// What could go wrong.
    pub why: WhyRisky,
}

/// What could go wrong with a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhyRisky {
    /// Much of it would be gone. Empty lines are not counted.
    MostIsLost {
        /// How many of its lines are in none of the changed files afterwards.
        lost: usize,
        /// How many lines it has now.
        of: usize,
        /// The first of the lost lines, for the user to judge by.
        first: Vec<String>,
    },
    /// It holds passwords or keys, and Git usually has no copy. Its lines are not shown, because the request is saved.
    HoldsSecrets,
}

/// Whether it may be done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Approval {
    /// Yes, this once.
    Once,
    /// Yes, and so may everything the offered grant covers later.
    ForSession,
    /// No. The model is told why when the user gave a reason.
    Refused(Option<Reason>),
}

/// What the user allowed for the rest of the session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Grant {
    /// Every command of this program that only looks.
    Program(String),
    /// This command only, word for word and in this folder. Used for everything else.
    ExactCommand {
        /// The program.
        program: String,
        /// Its arguments.
        arguments: Vec<String>,
        /// The folder.
        folder: WorkspacePath,
    },
    /// Every page that is served on this port of this computer.
    LocalPort(u16),
}

/// The one place where the user's agreement is asked for. [`AskingCommands`](crate::tools::AskingCommands) uses it for
/// every command, and [`AskingFiles`](crate::tools::AskingFiles) for changes that destroy something.
///
/// Every implementation must:
/// - answer from what the user allowed for this chat, if that covers the request, and ask the
///   [`Host`](crate::protocol::Host) otherwise;
/// - refuse when nobody can answer;
/// - save every answer as `RunEvent::ApprovalAnswered` before giving it, and refuse when it cannot be saved;
/// - keep what is allowed for the session in memory only, apart for each chat;
/// - ask about one thing at a time in each chat.
///
/// It is never asked about something the pass refuses, so an approval cannot override the pass.
///
/// Implementations: the session's, and fixed answers for tests.
#[async_trait]
pub trait Approver: Send + Sync {
    /// Gets an answer, and waits for the user if needed.
    async fn approve(&self, request: ApprovalRequest, scope: &RunScope) -> Approval;
}
