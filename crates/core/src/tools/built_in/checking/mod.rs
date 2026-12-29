//! Checking the project: does it compile, do its tests pass.
//!
//! `run_check.rs`, `project_info.rs` and `save_checks.rs` are tools. `after_changes.rs` is the quick check that
//! `apply_changes` makes after each change. Both ways use `projects` to find the commands, `run_checks.rs` to run them,
//! `errors` to read what is wrong, and `report.rs` to write the answer.
//!
//! Any language can be supported while the agent works. When no description fits, `run_check` tells the model to find out
//! how the project is checked, and `save_checks` keeps that for every later chat. A description is only a few commands.
//! We did not let the model write a script for it, because a mistake in one could call a broken project fine, and the
//! user would approve the script without seeing the real command.
//!
//! Known weakness: a saved command can be wrong too, even one that always succeeds. The answer names each command, the
//! user is asked before it first runs, and the file is there to read.

mod after_changes;
mod errors;
mod project_info;
mod projects;
mod report;
mod run_check;
mod run_checks;
mod save_checks;
#[cfg(test)]
mod tests;

pub use after_changes::{AfterChanges, QuickCheck};
pub use project_info::ProjectInfo;
pub use run_check::RunCheck;
pub use run_checks::RunChecks;
pub use save_checks::SaveChecks;
