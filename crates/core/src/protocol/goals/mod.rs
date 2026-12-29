//! What [`goals`](crate::goals) shares.

mod open_goal;

/// How a review is named among the finish checks of a run.
pub const GOAL_REACHED: &str = "goal_reached";

pub use open_goal::{GoalChange, GoalChoice, GoalReview, GoalVerdict, OpenGoal};
