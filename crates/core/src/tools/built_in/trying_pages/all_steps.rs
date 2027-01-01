//! Does several steps, and says how each went.

use super::{
    pages::{failed, Found, Pages},
    steps::{NotDone, Step},
    telling,
};
use crate::{
    protocol::{RunScope, ToolOutcome, ToolProblem},
    tools::BrowserError,
};

/// The most steps of one call.
const MOST_STEPS: usize = 40;

/// Does one after another until one fails. `not_done` says what it means that there is nothing to go on with.
pub async fn carry_out_all(
    steps: &[Step],
    pages: &Pages,
    not_done: fn(BrowserError) -> ToolOutcome,
    scope: &RunScope,
) -> Result<Found, ToolOutcome> {
    if steps.is_empty() || steps.len() > MOST_STEPS {
        let why = format!("Give between 1 and {MOST_STEPS} steps.");
        return Err(failed(ToolProblem::BadArguments, why));
    }
    let mut lines = Vec::new();
    let mut broke = false;
    for (place, step) in steps.iter().enumerate() {
        let title = format!("{}. {}", place + 1, step.title());
        match shown(step, pages, scope).await {
            Ok(()) => lines.push(format!("{title}: done")),
            Err(NotDone::Browser(error)) => return Err(not_done(error)),
            Err(NotDone::Because(why)) => {
                lines.push(format!("{title}: FAILED. {why}"));
                let left = steps.len() - place - 1;
                if left > 0 {
                    lines.push(format!("The {left} steps after it were not done."));
                }
                broke = true;
                break;
            }
        }
    }
    let report = pages.report(scope).await.map_err(not_done)?;
    let text = format!("{}\n\n{report}", lines.join("\n"));
    if broke {
        Err(failed(ToolProblem::WorkFailed, text))
    } else if steps.iter().any(Step::checks) {
        Ok(Found::tried(text, pages.tried))
    } else {
        Ok(text.into())
    }
}

/// Does a step while the user can follow it.
async fn shown(step: &Step, pages: &Pages, scope: &RunScope) -> Result<(), NotDone> {
    let title = step.title().replace("wait_for", "wait for");
    telling::step(title, step.carry_out(pages), NotDone::why, scope).await
}
