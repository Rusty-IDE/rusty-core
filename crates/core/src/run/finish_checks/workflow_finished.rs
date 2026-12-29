//! Whether the workflow the user started is done.

use async_trait::async_trait;

use crate::{
    protocol::{CheckName, CheckResult, Fact, RunScope, WORKFLOW_FINISHED, WORKFLOW_STEP},
    run::{FinishCheck, WorkDone},
};

/// Passes when every step is behind it, or when the last thing the agent did was to say that it waits for the user. Applies
/// only while a workflow is open. The gatekeeper adds it to every run that works on one.
///
/// A run that ends in the middle loses nothing: the next message goes on at the same step.
pub struct WorkflowFinished(CheckName);

impl Default for WorkflowFinished {
    fn default() -> Self {
        Self(CheckName(WORKFLOW_FINISHED.into()))
    }
}

#[async_trait]
impl FinishCheck for WorkflowFinished {
    fn name(&self) -> &CheckName {
        &self.0
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        work.workflow.is_some_and(|open| open.current().is_some())
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let waits = work.facts.last() == Some(&Fact::WorkflowWaits);
        let step = work.workflow.and_then(|open| open.current());
        let Some(step) = step.filter(|_| !waits) else {
            return CheckResult::Passed;
        };
        CheckResult::NotFinished {
            text: format!(
                "The step \"{}\" of the workflow is still open. Go on with it, and report it with {WORKFLOW_STEP}. When only \
                 the user can help, call {WORKFLOW_STEP} with \"wait\" and then ask them.",
                step.title
            ),
        }
    }
}
