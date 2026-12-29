//! Whether an investigation was left open.

use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::{
    protocol::{CaseStatus, CheckName, CheckResult, Fact, RunScope},
    run::{FinishCheck, WorkDone},
};

/// Passes when every case the run wrote in is finished or paused. Applies only when there is one.
///
/// Without this, an answer could come before the claims it rests on were decided.
pub struct CasesClosed(CheckName);

impl Default for CasesClosed {
    fn default() -> Self {
        Self(CheckName("cases_closed".into()))
    }
}

#[async_trait]
impl FinishCheck for CasesClosed {
    fn name(&self) -> &CheckName {
        &self.0
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        !cases(work.facts).is_empty()
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let cases = cases(work.facts).into_iter();
        let open = cases.filter(|(_, status)| *status == CaseStatus::Open);
        let open: Vec<_> = open.map(|(case, _)| case).collect();
        if open.is_empty() {
            return CheckResult::Passed;
        }
        CheckResult::NotFinished {
            text: format!(
                "This investigation is still open: {}. Decide its claims and close it with the step \"finish\" of \
                 case_file. When only the user can help, use \"pause\".",
                open.join(", ")
            ),
        }
    }
}

/// Every case the run wrote in, as it was saved last.
fn cases(facts: &[Fact]) -> BTreeMap<&str, CaseStatus> {
    let saved = facts.iter().filter_map(|fact| {
        let Fact::CaseSaved { case, status } = fact else {
            return None;
        };
        Some((case.as_str(), *status))
    });
    saved.collect()
}
