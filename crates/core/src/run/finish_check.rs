//! Checks before a run may call itself finished.

use async_trait::async_trait;

use crate::protocol::{CheckName, CheckResult, Fact, OpenWorkflow, RunScope, UserMessage};

/// How often a failed check may send the agent back.
pub const ROUNDS: u32 = 3;

/// How often it may do so after that, each time only when files changed since the last round. A large task that
/// moves on gets the time it needs, and one that stands still ends.
pub const ROUNDS_WITH_PROGRESS: u32 = 20;

/// Decides whether one part of the work is really done.
///
/// Every implementation must:
/// - decide from the facts. The answer only shows what the model claims, never that it is true;
/// - write a failure text the model can act on;
/// - return `CouldNotRun` when the check itself did not work, so the model is not blamed for it.
#[async_trait]
pub trait FinishCheck: Send + Sync {
    /// Its name, as used in the pass.
    fn name(&self) -> &CheckName;

    /// Whether the agent reads only once that it did not pass, or once more after each review of a goal. After that the run
    /// can end, and says that it did not.
    fn sends_back_once(&self) -> bool {
        false
    }

    /// Whether it matters for what happened, such as only when files changed.
    fn applies(&self, work: &WorkDone<'_>) -> bool;

    /// Does the check.
    async fn check(&self, work: &WorkDone<'_>, scope: &RunScope) -> CheckResult;
}

/// What a run was asked and what it did.
#[derive(Debug, Clone, Copy)]
pub struct WorkDone<'a> {
    /// What the user asked, messages sent during the run included.
    pub requests: &'a [UserMessage],
    /// Everything that happened, in order.
    pub facts: &'a [Fact],
    /// The workflow the run works on, as it is now.
    pub workflow: Option<&'a OpenWorkflow>,
    /// The answer the model wants to finish with.
    pub answer: &'a str,
}
