//! Whether the run left the code worse than it was.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use tokio::time::timeout;

use super::ProjectAnalysis;
use crate::{
    protocol::{CheckName, CheckResult, Fact, Reason, RunScope},
    run::{FinishCheck, WorkDone},
    tools::{ChangedFile, OpenChanges},
};

/// The name of the check, for requests that ask for it.
pub const CODE_NOT_WORSE: &str = "code_not_worse";

/// How long it may take. The user waits for the answer meanwhile.
const TIME: Duration = Duration::from_secs(120);

/// Passes when the changed files are as good as before and follow the rules of the project. Applies only when something can
/// have changed.
///
/// It sends the agent back once. Code can have a good reason to be longer or more complex, and an agent that has to go on
/// until a number is right would rewrite what nobody asked for.
pub(crate) struct CodeNotWorse {
    name: CheckName,
    analysis: Arc<dyn ProjectAnalysis>,
    changes: OpenChanges,
}

impl CodeNotWorse {
    /// Made for each run, because it looks at the changes of that one.
    pub fn new(analysis: Arc<dyn ProjectAnalysis>, changes: OpenChanges) -> Self {
        Self {
            name: CheckName(CODE_NOT_WORSE.into()),
            analysis,
            changes,
        }
    }

    async fn look(&self) -> CheckResult {
        let mut changed = match self.changes.files().await {
            Ok(changed) => changed,
            Err(problem) => return CheckResult::CouldNotRun(Reason::new(problem.to_string())),
        };
        changed.retain(|file: &ChangedFile| file.after.is_some());
        if changed.is_empty() {
            return CheckResult::Passed;
        }
        match self.analysis.made_worse(&changed).await {
            Ok(None) => CheckResult::Passed,
            Ok(Some(what)) => CheckResult::NotFinished {
                text: format!(
                    "Your changes made this code worse, or they break a rule of the project:\n\n{what}\n\nCorrect that now, \
                     without changing what the code does or going beyond your task. If it has to stay like this, say why in \
                     your answer. You are told this only once."
                ),
            },
            Err(problem) => CheckResult::CouldNotRun(Reason(problem.0)),
        }
    }
}

#[async_trait]
impl FinishCheck for CodeNotWorse {
    fn name(&self) -> &CheckName {
        &self.name
    }

    fn sends_back_once(&self) -> bool {
        true
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        let can_change = |fact: &Fact| {
            matches!(
                fact,
                Fact::FileChanged { .. } | Fact::CommandRan { .. } | Fact::CheckRan { .. }
            )
        };
        work.facts.iter().any(can_change)
    }

    async fn check(&self, _: &WorkDone<'_>, scope: &RunScope) -> CheckResult {
        let too_long = || CheckResult::CouldNotRun(Reason::new("measuring the code took too long"));
        tokio::select! {
            result = timeout(TIME, self.look()) => result.unwrap_or_else(|_| too_long()),
            () = scope.cancel.cancelled() => CheckResult::CouldNotRun(Reason::new("the run was stopped")),
        }
    }
}
