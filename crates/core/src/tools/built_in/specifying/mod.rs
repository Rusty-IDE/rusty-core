//! The tools for changes that are written down before they are built, one for each of the four skills.
//!
//! - `check_spec.rs`, for `spec-write`: has the spec its form?
//! - `check_tasks.rs`, for `spec-design`: does a task fulfil each criterion, and is there what the tasks name?
//! - `finish_task.rs`, for `spec-build`: runs the check of a task, and ticks it.
//! - `archive_change.rs`, for `spec-archive`: puts the requirements into the capabilities, and the change into the archive.
//!
//! `change_folder.rs` finds the files. What they mean is in [`specs`](crate::specs).
//!
//! The first two only read, so the agent can use them as often as it likes. The other two do what the agent did by hand before. It
//! could tick what does not work, or lose a requirement on the way to another file.

mod archive_change;
mod change_folder;
mod check_spec;
mod check_tasks;
mod finish_task;
#[cfg(test)]
mod tests;

pub use self::{
    archive_change::ArchiveChange, check_spec::CheckSpec, check_tasks::CheckTasks,
    finish_task::FinishTask,
};
use crate::{
    protocol::{ToolOutcome, ToolProblem},
    specs::Found,
};

/// What the model reads about a file that was checked. `next` follows when nothing is wrong.
fn report(found: &Found, good: &str, next: &str) -> ToolOutcome {
    let list = |heading: &str, lines: &[String]| {
        (!lines.is_empty()).then(|| format!("{heading}\n- {}", lines.join("\n- ")))
    };
    let first = list(
        "NOT READY. Correct these, and check again:",
        &found.mistakes,
    );
    let hints = list(
        "Look at these, and leave them when they are meant:",
        &found.hints,
    );
    let is_good = first.is_none();
    let first = first.unwrap_or_else(|| format!("READY. {good}"));
    let next = is_good.then(|| next.to_owned());
    let parts: Vec<_> = [Some(first), hints, next].into_iter().flatten().collect();
    ToolOutcome::Done {
        text: parts.join("\n\n"),
        facts: Vec::new(),
    }
}

/// Nothing was done, because something else has to be done first.
fn not_yet(text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::BadArguments,
        text,
        facts: Vec::new(),
    }
}
