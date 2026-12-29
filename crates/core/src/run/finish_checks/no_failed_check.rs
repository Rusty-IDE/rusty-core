//! Whether a project check failed and never passed again.

use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::{
    protocol::{CheckCovers, CheckName, CheckRanResult, CheckResult, Fact, RunScope},
    run::{FinishCheck, WorkDone},
};

/// Passes when the last result of every check of every project is good. Applies only when a check ran.
///
/// It starts nothing itself, because a test run at the end can take long and nobody asked for it. Every change is
/// followed by a quick check, so a project that does not compile is noticed.
pub struct NoFailedCheck(CheckName);

impl Default for NoFailedCheck {
    fn default() -> Self {
        Self(CheckName("no_failed_check".into()))
    }
}

#[async_trait]
impl FinishCheck for NoFailedCheck {
    fn name(&self) -> &CheckName {
        &self.0
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        let mut facts = work.facts.iter();
        facts.any(|fact| matches!(fact, Fact::CheckRan { .. }))
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let failed = failed(work.facts);
        if failed.is_empty() {
            return CheckResult::Passed;
        }
        let lines: Vec<_> = failed.iter().map(|check| format!("- {check}")).collect();
        CheckResult::NotFinished {
            text: format!(
                "These checks failed and did not pass since:\n{}\nCorrect the problem and run them again with run_check. \
                 If a check failed before your work began, say so in your answer.",
                lines.join("\n")
            ),
        }
    }
}

/// The checks that failed and did not pass since, such as `test in app`. When only one test passes, a failure of the
/// whole check stays.
fn failed(facts: &[Fact]) -> Vec<String> {
    let mut failed = BTreeMap::new();
    for fact in facts {
        let Fact::CheckRan {
            name,
            project,
            result,
            covers,
        } = fact
        else {
            continue;
        };
        let check = format!("{name} in {}", project.as_str());
        match result {
            CheckRanResult::Failed if failed.get(&check) == Some(&CheckCovers::Everything) => {}
            CheckRanResult::Failed => {
                failed.insert(check, *covers);
            }
            CheckRanResult::Passed => {
                if *covers == CheckCovers::Everything || failed.get(&check) == Some(covers) {
                    failed.remove(&check);
                }
            }
        }
    }
    failed.into_keys().collect()
}
