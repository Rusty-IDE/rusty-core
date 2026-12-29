//! What the agent reads about its goal.

use crate::protocol::{GoalChange, GoalVerdict, OpenGoal};

const HOW: &str = "Work until all of it is reached. When you stop, a reviewer reads the project and compares it with the \
                   goal, and you go on when something is missing. Large or difficult work is no reason to stop, to do \
                   something easier or to cancel tasks: take it in steps that leave the project working. Stop early only \
                   when you need something that nobody but the user can give, and do first all that does not depend on it.";

/// Something that happened to the goal.
pub(crate) fn about_change(change: &GoalChange) -> String {
    let review = match change {
        GoalChange::Set => return format!("The next message of the user is a goal. {HOW}"),
        GoalChange::Left => return "The user gave up the goal. Do not go on with it.".into(),
        GoalChange::Reviewed(review) => review,
    };
    let text = &review.text;
    match review.verdict {
        GoalVerdict::Done => format!("A reviewer found that the goal is reached:\n{text}"),
        GoalVerdict::Blocked => {
            format!("A reviewer found that only the user can help now:\n{text}")
        }
        GoalVerdict::Nearer | GoalVerdict::NotNearer => format!(
            "A reviewer compared the project with the goal. It is not reached yet:\n{text}\n\nGo on with what is missing. The \
             reviewer has not seen this conversation. When it is wrong somewhere, say in your answer what shows it."
        ),
    }
}

/// Everything about it. The model reads it with a summary.
pub(crate) fn whole_goal(goal: &OpenGoal) -> String {
    let mut text = format!("The user set a goal. {HOW}\n{}", said(goal));
    if let Some(review) = goal.reviews.last() {
        let review = about_change(&GoalChange::Reviewed(review.clone()));
        text.push_str(&format!("\n{review}"));
    }
    text
}

/// The goal, and what the user wrote since.
pub(super) fn said(goal: &OpenGoal) -> String {
    let mut said = goal.said.iter();
    let first = said.next().map_or("", |text| &text[..]);
    let mut text = format!("<goal>\n{first}\n</goal>");
    for later in said {
        text.push_str(&format!(
            "\nLater the user wrote:\n<message>\n{later}\n</message>"
        ));
    }
    text
}
