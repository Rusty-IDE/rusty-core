//! Which MCP servers a run may use. Their tools are not known yet, so each server gets one rule.

use super::Available;
use crate::{
    protocol::{McpRule, McpServer, McpTools, Mode, Reason},
    recipe::{Recipe, WantedTools},
};

/// One rule for every server the request wants.
pub(super) fn mcp_rules(recipe: &Recipe, available: &Available) -> Vec<McpRule> {
    let rule = |server| mcp_rule(server, recipe, available);
    recipe.mcp_servers.iter().map(rule).collect()
}

/// The rule for one server. Its tools may write only when the run may really write files.
fn mcp_rule(server: &McpServer, recipe: &Recipe, available: &Available) -> McpRule {
    let refused = |why: &str| McpTools::Refused(Reason::new(why));
    let tools = if available.parent.is_some() {
        refused("a sub-agent gets no MCP servers")
    } else if recipe.tools == WantedTools::None {
        refused("the request wants no tools")
    } else if recipe.mode == Mode::Execute {
        McpTools::All
    } else {
        McpTools::OnlyReading
    };
    McpRule {
        server: server.clone(),
        tools,
    }
}
