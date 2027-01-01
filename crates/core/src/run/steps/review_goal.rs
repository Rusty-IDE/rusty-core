//! A part of step 4: ask a reviewer whether the goal is reached.

use crate::{
    goals::{reviewer_task, understood, Evidence},
    protocol::{
        CheckName, CheckReport, CheckResult, Entry, GoalChange, GoalReview, GoalVerdict, Reason,
        RunEvent, RunOutcome, RunScope, GOAL_REACHED,
    },
    run::{
        next::{Next, NotSaved},
        progress::RunState,
        Parts,
    },
};

/// How many reviews in a row may find nothing nearer. Then more of the same does not help.
const MOST_STUCK: u32 = 3;

/// Looks at the work with fresh eyes, after the finish checks passed or had enough rounds. `not_passed` names the others.
///
/// - Reached, or only the user can help: finish.
/// - Not reached: the model reads what is missing and goes on. The other checks get all their rounds again.
/// - Without progress for the third time: stop. The user decides what happens with the changes.
/// - The review did not work: finish, and name it. The goal stays open, so the next message goes on with it.
pub(super) async fn review_goal(
    mut not_passed: Vec<CheckName>,
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    let Some(goal) = state.progress.open_goal() else {
        return Ok(Next::Finish(RunOutcome::Completed { not_passed }));
    };
    let task = reviewer_task(&Evidence {
        goal,
        facts: &state.progress.facts,
        answer: &state.progress.answer,
    });
    let review = understood(parts.sub_agents.review(task, scope).await);
    if scope.cancel.is_cancelled() {
        return Ok(Next::PrepareTurn);
    }
    parts.save(report(&review), scope).await?;
    let Ok(review) = review else {
        not_passed.push(CheckName(GOAL_REACHED.into()));
        return Ok(Next::Finish(RunOutcome::Completed { not_passed }));
    };
    let entry = Entry::Goal(GoalChange::Reviewed(review.clone()));
    parts.context.record(entry).await?;
    let stuck = state.progress.reviewed(review.clone());
    state.inbox.look();
    if !state.inbox.is_empty() {
        return Ok(Next::PrepareTurn);
    }
    Ok(next_after(&review, stuck, not_passed))
}

/// `stuck` is how many reviews in a row found nothing nearer.
fn next_after(review: &GoalReview, stuck: u32, mut not_passed: Vec<CheckName>) -> Next {
    match review.verdict {
        GoalVerdict::Done => Next::Finish(RunOutcome::Completed { not_passed }),
        GoalVerdict::Blocked => {
            not_passed.push(CheckName(GOAL_REACHED.into()));
            Next::Finish(RunOutcome::Completed { not_passed })
        }
        GoalVerdict::NotNearer if stuck >= MOST_STUCK => {
            let why = format!(
                "{stuck} reviews in a row found the goal no nearer. The last one: {}",
                review.text
            );
            Next::Finish(RunOutcome::Stopped(Reason(why)))
        }
        GoalVerdict::Nearer | GoalVerdict::NotNearer => Next::PrepareTurn,
    }
}

fn report(review: &Result<GoalReview, Reason>) -> RunEvent {
    match review {
        Ok(review) => RunEvent::GoalReviewed(review.clone()),
        Err(why) => RunEvent::FinishChecked(vec![CheckReport {
            check: CheckName(GOAL_REACHED.into()),
            result: CheckResult::CouldNotRun(why.clone()),
        }]),
    }
}
