//! Letting a tool start another agent for a part of the work.

use async_trait::async_trait;

use crate::protocol::{Reason, RunOutcome, RunScope};

/// The tool that starts them. A run without it has no reviewer for a goal either.
pub const START_AGENT: &str = "start_agent";

/// Starts sub-agents.
///
/// Every implementation must:
/// - send the request through the gatekeeper, with this run as its parent, so a sub-agent never may do more;
/// - give it an empty conversation of its own, so it knows only the task;
/// - give it what is left of this run's limits, and count what it uses towards them;
/// - save `RunEvent::AgentStarted` and `AgentFinished` in this run, so the app can show and follow it;
/// - stop it when this run is cancelled.
///
/// Implementations: the front door's, which starts them like any other run, and fixed answers for tests.
#[async_trait]
pub trait SubAgents: Send + Sync {
    /// Starts one and waits until it is done. It sees nothing of the conversation but this task.
    async fn run(&self, task: String, scope: &RunScope) -> Result<AgentAnswer, AgentNotStarted>;

    /// The same for one that judges work. The user may have picked another model for that.
    async fn review(&self, task: String, scope: &RunScope) -> Result<AgentAnswer, AgentNotStarted> {
        self.run(task, scope).await
    }
}

/// What a sub-agent gave back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAnswer {
    /// How its run ended.
    pub outcome: RunOutcome,
    /// Its last message.
    pub text: String,
}

/// A sub-agent could not start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .0.0)]
pub struct AgentNotStarted(pub Reason);
