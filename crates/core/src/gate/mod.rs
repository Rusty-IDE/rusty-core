//! The gatekeeper: may this request run, and what may it do?
//!
//! # What it does
//! A request goes in. Either a [`RunPass`](crate::protocol::RunPass) comes out, which says what the run may do, or
//! every reason for refusing it. Read `gatekeeper.rs` first; the other files each answer one question:
//!
//! - `access.rs`: what does each mode allow?
//! - `tool_rules.rs`: may the run use this tool, and if not, why?
//! - `mcp_rules.rs`: which MCP servers may it use?
//! - `rejections.rs`: why can the run not start?
//! - `warnings.rs`: what should the user know?
//! - `available.rs`: what exists?
//!
//! # State it owns
//! None. It is plain functions: no I/O, no waiting, the same answer for the same input.
//!
//! # Why it is built this way
//! Permission decisions are in one place, are the same for every app, and can be read afterwards in the pass.
//!
//! # What we rejected
//! - Calling it a planner. Plan mode and plan documents are something else.
//! - Stages or a service. A small request should pass through one readable function.
//! - Judging every tool call here. The loop looks the rule up.
//! - Hooks for apps, and rules for single commands. Nobody has any; every command asks. Both can be added later.
//!
//! # Known weaknesses
//! - The tools of an MCP server are not known yet, so there is one rule for the whole server.
//! - Sub-agents cannot split up their own work.

mod access;
mod available;
mod gatekeeper;
mod mcp_rules;
mod rejections;
#[cfg(test)]
mod tests;
mod tool_rules;
mod warnings;

pub use access::access_in;
pub use available::{Available, AvailableModel, ParentRun};
pub use gatekeeper::let_in;
pub use warnings::usable_small_model;
