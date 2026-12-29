//! Runs one piece of work, such as a tool call, and makes sure that it ends.

use std::{future::Future, panic::AssertUnwindSafe, pin::pin};

use futures::{future, FutureExt, TryFutureExt};

use crate::protocol::{RunScope, Timeout, ToolOutcome, ToolProblem, STOP_GRACE};

/// Waits for work until it is done, out of time or cancelled. A crash fails only this work.
///
/// `scope` must belong to this work alone, because running out of time cancels it.
pub(in crate::tools) async fn run_in_time(
    work: impl Future<Output = ToolOutcome>,
    limit: Timeout,
    scope: &RunScope,
) -> ToolOutcome {
    let work = AssertUnwindSafe(work).catch_unwind();
    let mut work = pin!(work.unwrap_or_else(|_| crashed()));
    tokio::select! {
        biased;
        outcome = &mut work => outcome,
        () = scope.cancel.cancelled() => stop_and_wait(work, scope).await,
        () = time_is_up(limit) => as_timed_out(stop_and_wait(work, scope).await),
    }
}

/// Tells the tool to stop and waits a little, so that it can still report what it changed.
async fn stop_and_wait(work: impl Future<Output = ToolOutcome>, scope: &RunScope) -> ToolOutcome {
    scope.cancel.cancel();
    let outcome = tokio::time::timeout(STOP_GRACE, work).await;
    outcome.unwrap_or_else(|_| ToolOutcome::Failed {
        problem: ToolProblem::Interrupted,
        text: "The tool did not stop when told and was cut off. It may have changed something: check before \
               you go on."
            .into(),
        facts: Vec::new(),
    })
}

/// Without this the model would read that the user stopped the call.
fn as_timed_out(outcome: ToolOutcome) -> ToolOutcome {
    match outcome {
        ToolOutcome::Stopped { facts } => ToolOutcome::Failed {
            problem: ToolProblem::TimedOut,
            text:
                "The tool took too long and was stopped before it was done. Ask for less at once."
                    .into(),
            facts,
        },
        ended @ (ToolOutcome::Done { .. } | ToolOutcome::Failed { .. }) => ended,
    }
}

async fn time_is_up(limit: Timeout) {
    match limit {
        Timeout::After(time) => tokio::time::sleep(time).await,
        Timeout::None => future::pending().await,
    }
}

fn crashed() -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::Internal,
        text: "The tool crashed. It may have changed something: check before you go on, and use another way."
            .into(),
        facts: Vec::new(),
    }
}
