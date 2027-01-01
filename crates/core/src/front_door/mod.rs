//! What apps use: the IDE, the daemon, workflows and anyone who embeds the core.
//!
//! # What it does
//! Builds a core from its parts, starts runs, and gives each caller a handle to follow and steer its run.
//!
//! Start reading at `start_run.rs`, which shows the whole way from a request to a working run. `available.rs` finds what
//! exists for it, `pick_model.rs` picks its model, `open_run.rs` puts together what the loop needs, and `working_run.rs` is the task in which it works.
//! `settle.rs` keeps or undoes what a run left open. `sub_agents.rs` starts the same kind of run for a tool, and waits for it.
//!
//! # State it owns
//! What all runs share until the app closes (`parts.rs`), and the channels of each run (`connections.rs`).
//!
//! # Why it is built this way
//! There is one way in. An app learns three types and never sees the loop, the context or a store at work.
//!
//! An event is saved first and shown then (`announced_events.rs`). A reader that falls behind reads what it missed from the
//! store, so a slow window never slows a run down, and never misses anything that matters.
//!
//! # What we rejected
//! - Letting apps put the loop together themselves. Each would do it differently, and one would forget the
//!   secret scan.
//! - An event callback on the host. There would be two streams to keep in step.
//! - Creating the tools after the gate. The gate has to know what each tool can do, so they would be created twice.
//!
//! # Known weaknesses
//! - The builder is the only place that knows every implementation, so it changes with every new part.
//! - A sub-agent that does not stop in time is no longer waited for. It still ends, but what it used is not counted.

mod announced_events;
mod available;
mod connections;
mod core;
mod core_builder;
mod goals;
mod mcp_servers;
mod open_run;
mod parts;
mod pick_model;
mod run_clock;
mod run_handle;
mod settle;
mod settle_notes;
mod skills;
mod start_error;
mod start_run;
mod stores;
mod sub_agents;
#[cfg(test)]
mod tests;
mod workflows;
mod working_run;

pub use self::core::{Core, OpenChat};
pub use core_builder::{BuildError, CoreBuilder};
pub use run_handle::{RunEnded, RunHandle};
pub use settle::SettleError;
pub use start_error::StartError;
pub use stores::Stores;
