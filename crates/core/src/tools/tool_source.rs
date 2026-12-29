//! Where tools come from.

use std::sync::Arc;

use async_trait::async_trait;

use super::ToolEnvironment;
use crate::protocol::{RunScope, Tool};

/// Gives a run its tools.
///
/// Every implementation must return them in the same order every time, because the provider's cache depends
/// on it.
///
/// Implementations: the built-in tools, the web tools, the tools that ask an analysis, tools of the old crates, and for now the tools the IDE still
/// has itself. MCP servers are not one, because they are only connected after the gate, see [`mcp`](crate::mcp). An IDE tool declares its access like any other. But it uses the IDE's own files and commands, so the
/// rules of [`Files`](super::Files) and [`Commands`](super::Commands) do not hold for it until it has moved here.
#[async_trait]
pub trait ToolSource: Send + Sync {
    /// The tools of this source. May connect to something first.
    async fn tools(
        &self,
        environment: &ToolEnvironment,
        scope: &RunScope,
    ) -> Result<Vec<Arc<dyn Tool>>, ToolSourceError>;
}

/// The tools could not be given.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ToolSourceError {
    /// The source, such as an MCP server, cannot be reached.
    #[error("{source_name} is not available: {problem}")]
    Unavailable {
        /// The source.
        source_name: String,
        /// What went wrong.
        problem: String,
    },
    /// The run was cancelled.
    #[error("cancelled")]
    Cancelled,
}
