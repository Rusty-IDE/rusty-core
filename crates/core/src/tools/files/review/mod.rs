//! Asks the user before a change destroys something.
//!
//! `losses.rs` says what would be lost, and `asking_files.rs` asks.
//!
//! # Why it is built this way
//! It stands in front of [`Files`](super::Files), so no tool can avoid it. Agents often rewrite a whole file when they
//! mean to change a part. In 26 saved questions about that, the user said no 14 times.
//!
//! # What we rejected
//! - A model that judges the change first. When it said "go on", the user still said no in 4 of 7 cases.
//! - Looking for texts such as "rest of the file unchanged". None was ever stopped by it, and a text that stands for much
//!   of a file is noticed by what is lost.
//! - Asking about CI and deploy files. They do nothing until a command pushes or deploys them, and that asks.
//!
//! # Known weaknesses
//! - Every call is judged alone. Many small cuts are not noticed, and lines moved by an earlier call count as lost.
//! - While Auto mode is on, the app agrees to everything.
//! - Commands and MCP tools change files without it. Commands have their own question.

mod asking_files;
mod losses;
#[cfg(test)]
mod tests;

pub use asking_files::AskingFiles;
