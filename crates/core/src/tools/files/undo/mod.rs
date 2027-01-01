//! Undoes everything an attempt changed in the workspace. An attempt is every run until the user
//! has decided about the changes.
//!
//! [`RecordingFiles`] and [`RecordingCommands`] stand in front of the real ones. They tell the [`Attempt`] what is about
//! to change, and it keeps the originals in a folder of its own:
//!
//! ```text
//! originals/   every file as it was before the attempt changed it first
//! copy/        the workspace as it was when it was last looked at
//! log          what was changed, one line each
//! points/      the changed files as they were at the end of a milestone, or when the last run began, see `points.rs`
//! ```
//!
//! `log.rs` reads and writes the log, `kept_files.rs` the folders. `stock.rs` finds what commands changed, and
//! `put_back.rs` undoes everything, and `parts.rs` keeps or undoes a part of one file.
//!
//! # Why it is built this way
//! Changes go to the disk at once, because commands and checks see only what is there. A tool says what it will change,
//! so its original is kept first. A command does not, so the workspace is compared with the copy before and after it.
//! Everything is written down before it happens, so an attempt can be undone after a crash as well.
//!
//! # What we rejected
//! - Changes only in memory. Of 223 saved runs that changed files, 206 ran a command or a check afterwards.
//! - Leaving it to Git. Not every workspace has it, and what the user has not committed must come back too.
//! - A copy of the workspace for each run. Build folders are large, and changes would have to be merged.
//!
//! # Known weaknesses
//! - What a command does outside the workspace stays. So do changes in files that are not looked at: those Git ignores,
//!   build results, and hidden folders. A Git commit stays as well.
//! - A file the user saves while a command runs looks like a change of the command. [`ChangedBy::Command`] says so.
//! - A new file with an old date, such as from an archive or moved and changed at once, may stay. It could be one that Git ignored until now, and
//!   deleting that would be worse.
//! - A change of only the permissions is not seen, and empty folders stay.

mod attempt;
mod kept_files;
mod log;
mod parts;
mod points;
mod put_back;
mod recording_commands;
mod recording_files;
mod stock;
#[cfg(test)]
mod tests;

pub use attempt::Attempt;
pub use log::ChangedBy;
pub use parts::{Part, PartChoice};
pub use recording_commands::RecordingCommands;
pub use recording_files::RecordingFiles;
