//! MCP servers: outside programs that offer tools.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::protocol::CredentialName;

/// An MCP server a run may use. It is saved with the pass, so it holds no secret, only their names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServer {
    /// The name the user gave it.
    pub name: String,
    /// How to reach it.
    pub connection: McpConnection,
    /// Every variable of the program, or header of the address, and the name of the credential with its value. All of them
    /// are treated as secret, because nobody can tell which ones are.
    pub credentials: Vec<(String, CredentialName)>,
    /// How long one call may take.
    pub answers_within: Duration,
}

/// How to reach an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpConnection {
    /// Start a program in the folder of the project and talk to it directly.
    Program {
        /// The program.
        program: String,
        /// Its arguments.
        arguments: Vec<String>,
    },
    /// Connect to an address.
    Address {
        /// The URL.
        url: String,
    },
}

/// A tool that a server offers, for the app to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedTool {
    /// The name the server gave it.
    pub name: String,
    /// What it does, in the words of the server. Often empty.
    pub about: String,
    /// Whether it changes nothing, as its server says.
    pub only_reads: bool,
}
