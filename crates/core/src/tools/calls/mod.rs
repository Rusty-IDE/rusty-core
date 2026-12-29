//! What happens to one tool call: whether it may run, what the model reads when not, and how it always ends.
//!
//! Read `toolbox.rs` first.

mod refusals;
#[cfg(test)]
mod tests;
mod time_limit;
mod toolbox;

pub(super) use time_limit::run_in_time;
pub use toolbox::{Toolbox, ToolboxError};
