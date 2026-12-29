//! Work that goes on until somebody else says that it is done.
//!
//! # What it does
//! The user writes a goal, and one run works on it. When the agent wants to stop, a reviewer compares the project with the
//! goal, and the agent goes on when something is missing. `told.rs` holds what the agent reads, `reviewer_task.rs` what the
//! reviewer reads, and `verdict.rs` understands its answer. The step of the loop is `run/steps/review_goal.rs`.
//!
//! # State it owns
//! None. A goal and its reviews are entries of the chat, and [`OpenGoal`](crate::protocol::OpenGoal) is worked out from
//! them.
//!
//! # Why it is built this way
//! An agent often stops too early, and it judges its own work kindly. The reviewer is a sub-agent: it has not seen the
//! conversation, can only read, and looks at the files itself. One long run keeps what the agent has read, while a new run
//! for each pass would begin from the start and do the same step again.
//!
//! # What we rejected
//! - A run for each pass. In the goals of the old core most passes ended after two minutes and named the same next step.
//! - Options such as a number of passes or the checks that must pass. The user can write them into the goal.
//! - Reading a score and a folder out of the goal with code. The old core did, took the words "refactor" and "The" for
//!   folders, measured nothing and called the goal reached.
//! - Believing the agent when it says that it is blocked. Mostly it was not.
//!
//! # Known weaknesses
//! - The reviewer uses the model of the chat, so a weak model also reviews weakly.
//! - It cannot run anything. It reads which checks ran last, and whether files changed since.
//! - Nothing ends a goal while the reviewer sees progress each time.
//! - Whether a goal asks for a score is the reviewer's decision, and so is what to measure. The numbers are in its review,
//!   so that the user can see when it measured the wrong folder.

mod reviewer_task;
#[cfg(test)]
mod tests;
mod told;
mod verdict;

pub(crate) use reviewer_task::{reviewer_task, Evidence};
pub(crate) use told::{about_change, whole_goal};
pub(crate) use verdict::understood;
