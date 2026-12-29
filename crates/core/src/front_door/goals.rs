//! The goal of a run.

use crate::{
    context::conversation::StoredConversation,
    protocol::{Entry, GoalChange, GoalChoice, OpenGoal},
    recipe::Recipe,
};

/// A new one when the user sets it. Otherwise the chat goes on with its own, unless that is reached.
pub(super) fn goal_of(recipe: &Recipe, chat: &StoredConversation) -> Option<OpenGoal> {
    match recipe.goal {
        Some(GoalChoice::Set) => Some(OpenGoal::default()),
        Some(GoalChoice::Leave) => None,
        None => chat.work_notes().goal.filter(OpenGoal::is_open),
    }
}

/// What to add to the chat before the user's message, when they set or gave up a goal.
pub(super) fn about_goal(choice: Option<GoalChoice>) -> Option<Entry> {
    Some(Entry::Goal(match choice? {
        GoalChoice::Set => GoalChange::Set,
        GoalChoice::Leave => GoalChange::Left,
    }))
}
