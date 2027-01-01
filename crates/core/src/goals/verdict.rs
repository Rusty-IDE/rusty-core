//! What the reviewer decided.

use crate::protocol::{AgentAnswer, AgentNotStarted, GoalReview, GoalVerdict, Reason, RunOutcome};

/// The review in what the reviewer answered, or why there is none.
///
/// Without a readable verdict nothing was shown to be nearer. That is safe: the agent goes on, and three in a row end the
/// run.
pub(crate) fn understood(
    answer: Result<AgentAnswer, AgentNotStarted>,
) -> Result<GoalReview, Reason> {
    let AgentAnswer { outcome, text } = answer.map_err(|problem| problem.0)?;
    match outcome {
        RunOutcome::Completed { .. } if text.trim().is_empty() => {
            return Err(Reason::new("the reviewer gave no answer"))
        }
        RunOutcome::Completed { .. } => {}
        RunOutcome::Cancelled => return Err(Reason::new("the review was stopped")),
        RunOutcome::LimitReached(why)
        | RunOutcome::Stopped(why)
        | RunOutcome::UsedUp { why, .. }
        | RunOutcome::Failed(why) => return Err(why),
        RunOutcome::Interrupted => return Err(Reason::new("the review broke off")),
    }
    let lines: Vec<_> = text.trim().lines().collect();
    let found = lines.iter().rposition(|line| verdict_in(line).is_some());
    let verdict = found.and_then(|place| verdict_in(lines[place]));
    let kept = lines.iter().enumerate();
    let kept = kept.filter(|(place, _)| Some(*place) != found);
    let kept: Vec<_> = kept.map(|(_, line)| *line).collect();
    Ok(GoalReview {
        verdict: verdict.unwrap_or(GoalVerdict::NotNearer),
        text: kept.join("\n").trim().into(),
    })
}

/// Models like to make such a line bold, or a heading.
fn verdict_in(line: &str) -> Option<GoalVerdict> {
    let line = line.replace(['*', '#', '`', '_'], "").to_lowercase();
    let word = line.trim().strip_prefix("verdict:")?.trim();
    let known = [
        ("done", GoalVerdict::Done),
        ("nearer", GoalVerdict::Nearer),
        ("not nearer", GoalVerdict::NotNearer),
        // What the reviewer of a milestone says.
        ("not done", GoalVerdict::NotNearer),
        ("blocked", GoalVerdict::Blocked),
    ];
    let mut known = known.into_iter();
    let found = known.find(|(name, _)| word.starts_with(name));
    found.map(|(_, verdict)| verdict)
}
