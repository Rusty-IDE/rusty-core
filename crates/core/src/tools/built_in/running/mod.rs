//! Running commands, now or in the background, and reading what they printed.
//!
//! `run_command.rs` is the tool the model uses most. `answered_command.rs` runs the command and writes the answer,
//! `shortening` leaves out what does not matter, and `kept_outputs.rs` keeps the full text for `read_output.rs`.
//! `start_job.rs` starts work in the background, `open_command.rs` does so with one that
//! goes on after the run or that the model types into, and `background_job.rs` looks after them. `wait_for_job.rs` waits until a
//! job has come far enough. The project checks use the
//! shortening, the kept outputs and the background start too.

mod answered_command;
mod background_job;
mod kept_outputs;
mod open_command;
mod program;
mod read_output;
mod run_command;
mod shortening;
mod shown_output;
mod start_job;
#[cfg(test)]
mod tests;
mod wait_for_job;

pub(super) use answered_command::{did_not_run, AnsweredCommand, PROOF_LIMITS};
pub use background_job::BackgroundJob;
pub use kept_outputs::KeptOutputs;
pub(super) use open_command::OpenCommand;
pub use program::Program;
pub use read_output::ReadOutput;
pub use run_command::RunCommand;
pub(super) use shortening::{as_on_screen, line_cut, shorten};
pub(super) use shown_output::{shown_output, shown_text};
pub(super) use start_job::{outcome_of, start_job};
pub(super) use wait_for_job::{accepts, after, Awaited, Waited};
