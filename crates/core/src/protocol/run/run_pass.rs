//! The pass of a run: what it may do, as written by the gatekeeper.

use serde::{Deserialize, Serialize};

use crate::protocol::{
    Access, CheckName, ContextSelection, ConversationId, Limits, McpServer, Mode, ModelChoice,
    ModelRef, OpenGoal, OpenWorkflow, Reason, ReplyFormat, RunId, SecretPolicy, ToolName,
};

/// What a run may do. Saved before the run starts and never changed afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunPass {
    /// The run.
    pub run: RunId,
    /// The chat it belongs to.
    pub conversation: ConversationId,
    /// The run that started this one, for a sub-agent.
    pub parent: Option<RunId>,
    /// How much the run may really do.
    pub mode: Mode,
    /// One rule per tool that exists, in the order of the tools.
    pub tools: Vec<ToolRule>,
    /// Rules for tools that are only known after connecting.
    pub mcp_servers: Vec<McpRule>,
    /// What goes into the context.
    pub context: ContextSelection,
    /// The workflow the run works on, and how far it was at the start.
    #[serde(default)]
    pub workflow: Option<OpenWorkflow>,
    /// The goal the run works on, as it was before the message of the request.
    #[serde(default)]
    pub goal: Option<OpenGoal>,
    /// Which models may be used.
    pub models: ModelChoice,
    /// Writes summaries and helps tools that shorten. `None` when the user has set none; the model of the run then writes the
    /// summaries.
    pub small_model: Option<ModelRef>,
    /// The form of the final answer.
    pub answer: ReplyFormat,
    /// When the run must stop.
    pub limits: Limits,
    /// The finish checks to consider. Each one decides from facts whether it applies.
    pub finish_checks: Vec<CheckName>,
    /// What to do with secrets in the model's input.
    pub secrets: SecretPolicy,
    /// What the user should know although the run may start, such as a model that is not on its provider's list.
    pub warnings: Vec<Reason>,
}

/// The rule for one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolRule {
    /// The tool.
    pub tool: ToolName,
    /// Whether the run may use it.
    pub ruling: Ruling,
}

/// Whether a run may use a tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ruling {
    /// It may.
    Allowed {
        /// The extra access the tool does not get. It works without: `apply_changes` still edits but runs no check.
        without: Vec<Access>,
    },
    /// It may not.
    Refused(Reason),
}

/// The rule for the tools of an MCP server, which are not known yet when the pass is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpRule {
    /// The server.
    pub server: McpServer,
    /// Which of its tools may be used. They run without asking.
    pub tools: McpTools,
}

/// Which tools of an MCP server a run may use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpTools {
    /// All of them.
    All,
    /// Only those the server marks as reading only. A tool without the mark counts as writing.
    OnlyReading,
    /// None, and why. The server is not started.
    Refused(Reason),
}

/// The request cannot run, with every reason and not only the first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejection {
    /// Why. Never empty.
    pub reasons: Vec<Reason>,
}
