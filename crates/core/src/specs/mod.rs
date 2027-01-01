//! Specs: what a change is for and how it is built, written down before it is built.
//!
//! # What it does
//! Understands the files of a change, and says what is wrong with them. `spec.rs` reads the requirements with their criteria,
//! `task.rs` the tasks, `checks.rs` the commands that prove a task, and `head.rs` how far the change is. `written_spec.rs` and
//! `written_tasks.rs` look for mistakes in the first two, `verification.rs` for criteria that nobody looked at, and `capability.rs`
//! puts a requirement into what the project can do.
//!
//! The four tools in `tools/built_in/specifying` use this, one for each step, and so does an app that shows the files.
//!
//! # State it owns
//! None. It gets texts and returns texts. Only to find out what exists does it look at the disk.
//!
//! # Why it is built this way
//! - Counting, comparing names and moving text is work for a program. A model forgets one criterion of thirty and does not
//!   notice. Whether a criterion is a good one is for the model and the user.
//! - A mistake is something that is wrong for sure. What may be meant is only a hint, so that nobody has to work around a rule.
//!
//! # Known weaknesses
//! - Only the English words of the form are known, such as `Capability:` and `Check:`.
//! - Whether a check tests the criterion that it is written for, nobody can count. The review of a milestone looks at that.

mod capability;
mod checks;
mod head;
mod numbers;
mod spec;
mod task;
#[cfg(test)]
mod tests;
mod verification;
mod written_spec;
mod written_tasks;

pub(crate) use self::{
    capability::{with_requirement, Changed},
    checks::as_command,
    head::with_status,
    spec::Spec,
    verification::not_shown,
    written_spec::spec_problems,
    written_tasks::{task_problems, Project},
};
pub use self::{
    checks::{base_of, TaskCheck},
    head::{value, without, Status},
    task::{ticked, Task, TaskFile},
};

/// What was found in a file.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Found {
    /// These are wrong for sure.
    pub mistakes: Vec<String>,
    /// These may be meant.
    pub hints: Vec<String>,
}
