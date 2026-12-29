//! Which tools of an MCP server a run may use.

use super::requests::{everything, mcp_server, request, RUN};
use crate::{
    gate::{let_in, Available},
    protocol::{McpTools, Mode},
    recipe::WantedTools,
};

fn rule_for_jira(mode: Mode, available: &Available) -> &'static str {
    let request = request(WantedTools::Usual)
        .mode(mode)
        .mcp_servers(vec![mcp_server("jira")]);
    let pass = let_in(RUN, request.build(), available).expect("the request is let in");
    match pass.mcp_servers[0].tools {
        McpTools::All => "all",
        McpTools::OnlyReading => "only reading",
        McpTools::Refused(_) => "refused",
    }
}

#[test]
fn its_tools_write_only_in_execute_mode() {
    let table = [
        (Mode::Execute, "all"),
        (Mode::Plan, "only reading"),
        (Mode::Virtual, "only reading"),
    ];
    for (mode, expected) in table {
        assert_eq!(rule_for_jira(mode, &everything()), expected, "{mode:?}");
    }
}
