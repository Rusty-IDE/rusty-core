//! Running programs, and asking the user first.
//!
//! Tools see only [`Commands`]. `asking_commands.rs` asks, `risk.rs` rates, and `local_commands.rs` starts the program.
//! `running_command.rs` follows it until it ends. `talk.rs` is for a program that stays open and gets lines, and
//! `debuggers.rs` knows the usual ones of that kind. `installed.rs` looks whether a program is there, and
//! `copies.rs` says where copies of a project are.

mod asking_commands;
mod build_turns;
mod copies;
mod debuggers;
mod installed;
mod interface;
mod known_programs;
mod local_commands;
mod process_group;
mod risk;
mod running_command;
mod talk;
#[cfg(test)]
mod tests;

pub use asking_commands::AskingCommands;
pub(crate) use copies::COPIES;
pub use debuggers::{debugger_of, Debugger};
pub(crate) use installed::is_installed;
pub use interface::{CommandEnd, CommandError, CommandResult, Commands};
pub use local_commands::LocalCommands;
pub(in crate::tools) use process_group::ProcessGroup;
pub use risk::{offered_grant, rate};
pub use talk::{Line, Printed, Talk};
