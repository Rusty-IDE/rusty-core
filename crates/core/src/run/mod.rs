//! The loop.
//!
//! # What it does
//! Works through one request in five steps: prepare the turn, ask the model, run the tools, check whether the
//! work is finished, finish. It obeys the pass and makes no permission decisions of its own.
//!
//! `run_loop.rs` goes from step to step, and `steps` holds one file for each. `limits.rs`, `left.rs`, `progress.rs` and
//! `watcher.rs` hold the rules that only count and compare.
//!
//! # State it owns
//! What a run remembers while it works, in three groups: its progress, what it used, and its inbox. The conversation
//! belongs to the context.
//!
//! # Why it is built this way
//! The loop reads like the description of the product, and "which step are we in?" has one answer. A stopped run ends
//! in one place, so no step has to think of it. An answer is only a proposal: what tools reported decides.
//!
//! # What we rejected
//! - Commands and effects as the visible structure. It is well tested, but it hides the steps.
//! - One interface for all steps. Nobody used them through it, and each step needed three functions and two types.
//! - Starting tools while the model is still replying. 93% of replies with tool calls hold only one, so it saves little,
//!   and two steps would be active.
//! - A second model that watches the run. The old core had one. A goal has its reviewer already, and in a chat the user is
//!   there.
//! - A setting for whether a run in circles is stopped. No caller needs another answer.
//!
//! # Known weaknesses
//! - Limits are looked at between turns, so a long reply or tool can go past them. So can sub-agents that work at the
//!   same time, because each one gets all that is left. The time the user takes to answer a
//!   question counts, and a pause does not.
//! - Finish checks only count and compare. A run can end with checks that did not pass, and says so.
//! - A provider that is overloaded for hours ends the run. The next message goes on from the saved conversation.
//! - Not built yet: choosing the model automatically.

mod finish_check;
mod finish_checks;
mod inbox;
mod left;
mod limits;
mod next;
mod parts;
mod progress;
mod run_loop;
mod steps;
#[cfg(test)]
mod tests;
mod watcher;

pub use finish_check::{FinishCheck, WorkDone, ROUNDS, ROUNDS_WITH_PROGRESS};
pub use finish_checks::{
    CasesClosed, NoFailedCheck, PagesCanOpen, TasksDone, TasksNotDropped, WorkTested,
    WorkflowFinished, WORK_TESTED,
};
pub use inbox::{Inbox, InboxMessage, InboxSender};
pub use left::what_is_left;
pub use parts::Parts;
pub use run_loop::{run, RunEnd};
