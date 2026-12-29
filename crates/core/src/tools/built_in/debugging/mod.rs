//! Stopping a program where it goes wrong, and looking at its values.
//!
//! The usual text debuggers do the work. `debugger.rs` is the tool, `session.rs` types lines into an open debugger and
//! waits for the answer, and `known.rs` holds what differs: how each one says that it is ready, and its commands.
//!
//! Why text and no debug protocol: every language has such a debugger, and the old core's protocol client had 2,900 lines
//! and knew neither Java nor JavaScript.
//!
//! Known weaknesses: each debugger has its own commands, which a weak model may mix up. A debugger can run any code in the
//! program it debugs, and nobody is asked about a line for one we know.

mod debugger;
mod known;
mod session;
#[cfg(test)]
mod tests;

pub use debugger::DebuggerTool;
