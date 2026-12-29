//! The only way for the loop to use a tool.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::protocol::{
    Reason, RunScope, ToolCall, ToolCallRequest, ToolName, ToolOutcome, ToolSpec,
};

/// Decides about tool calls and runs them: find, permit, read, check, run, report.
///
/// Every implementation must:
/// - give the same decision for the same request, with no I/O in `decide`;
/// - refuse a malformed call and never repair it;
/// - refuse in `run` a call that its own rules do not allow;
/// - return `specs` in the same order every time for the same `open`, because the provider's cache depends on it.
///
/// `open` names the tools of skills that the model has now. The loop keeps them, see
/// [`Fact::SkillOpened`](crate::protocol::Fact::SkillOpened).
///
/// Implementations: `Toolbox`, and a fake for tests of the loop.
#[async_trait]
pub trait ToolRunner: Send + Sync {
    /// The tools the model is told about: those the run may use.
    fn specs(&self, open: &[ToolName]) -> Vec<ToolSpec>;

    /// Decides what happens to a call the model asked for.
    fn decide(&self, request: &ToolCallRequest, open: &[ToolName]) -> CallDecision;

    /// Whether a call may run beside others.
    fn order(&self, call: &ToolCall) -> CallOrder;

    /// Runs a call that was allowed.
    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome;
}

/// Whether tool calls of one reply may run at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallOrder {
    /// Together with its neighbours that may as well. Only for a tool whose access is `ReadFiles`
    /// alone, extra access included.
    Together,
    /// Alone, after everything before it and before everything after it.
    Alone,
}

/// What happens to a tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CallDecision {
    /// Run it.
    Run(ToolCall),
    /// Do not run it.
    Refuse(Refusal),
}

/// A refused tool call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// Why, for the user.
    pub reason: Reason,
    /// What the model reads: what was wrong and what the correct call looks like.
    pub text: String,
}
