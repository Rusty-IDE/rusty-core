//! MCP servers: outside programs that offer tools, such as one for Jira.
//!
//! # What it does
//! Connects to the servers a run may use and makes each of their tools a [`Tool`](crate::protocol::Tool) like any other. The
//! official library `rmcp` speaks the protocol; this folder is only a bridge to it.
//!
//! Read `open_servers.rs` first. `connection.rs` talks to one server, `mcp_tool.rs` passes on one call, and `names.rs` names the
//! tools.
//!
//! # State it owns
//! The open connections, until the app closes. A message then does not wait for a program to start again.
//!
//! # Why it is built this way
//! - It connects after the gate, so a server that the run may not use is never started.
//! - A server that does not work does not stop the run. The user and the model are told.
//! - A call that broke off is never repeated, because the server may have done it already.
//!
//! # What we rejected
//! - *Our own client,* as in the old core. The protocol changed so much in July 2026 that keeping up would be a job of its own.
//! - *The texts in which a server says how to use it.* They would be part of the instructions, where only trusted text belongs.
//!
//! # Known weaknesses
//! - Whether a tool only reads is what its server says.
//! - Every tool costs tokens in each request, also when it is not needed.
//! - A server that does not answer holds up each message until the time to connect is over.
//! - A server the user removed keeps running until the app closes, unless the app says so with `Core::close_mcp_server`.
//! - No signing in with OAuth, no WebSocket, and no questions of a server to the user.

mod connection;
mod mcp_tool;
mod names;
mod open_servers;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) use open_servers::{Offered, OpenServers, Surroundings};
