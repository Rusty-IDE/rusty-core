//! The tools of the MCP servers: for the app to show, and for a run once the gatekeeper has said which servers it may use.

use super::{parts::CoreParts, Core, StartError};
use crate::{
    mcp::{Offered, Surroundings},
    protocol::{
        ContextSelection, McpServer, OfferedTool, PartName, Reason, RunEvent, RunPass, Section,
    },
};

impl Core {
    /// Connects to a server and tells its tools, so that the app can show whether it works. No run is needed.
    pub async fn mcp_tools(&self, server: &McpServer) -> Result<Vec<OfferedTool>, Reason> {
        let parts = self.parts();
        parts.mcp_servers.look(server, &around(parts)).await
    }

    /// Ends a server that the user removed or turned off. Runs that use it keep it until they are over.
    pub fn close_mcp_server(&self, name: &str) {
        self.parts().mcp_servers.close(name);
    }
}

fn around(core: &CoreParts) -> Surroundings<'_> {
    Surroundings {
        credentials: core.credentials.as_ref(),
        workspace: &core.workspace,
        outputs: &core.outputs,
    }
}

/// The servers of a run.
pub(super) struct Servers {
    pub offered: Offered,
    /// The context of the pass. It also says which servers do not work, so that the model does not look for their tools.
    pub selection: ContextSelection,
}

/// Connects to the servers of the pass. One that does not work is saved as an event, for the user.
pub(super) async fn offered_by_servers(
    pass: &RunPass,
    core: &CoreParts,
) -> Result<Servers, StartError> {
    let around = around(core);
    let offered = core.mcp_servers.offer(&pass.mcp_servers, &around).await;
    let mut selection = pass.context.clone();
    if !offered.missing.is_empty() {
        let names: Vec<_> = offered.missing.iter().map(|it| it.name.as_str()).collect();
        let names = names.join(", ");
        selection.parts.push(Section {
            name: PartName("missing-mcp-servers".into()),
            text: format!(
                "The user set up these MCP servers, but they do not work now: {names}. Their tools are not there. When the \
                 request needs one, say so instead of looking for another way."
            ),
        });
    }
    for missing in &offered.missing {
        let event = RunEvent::ServerMissing {
            server: missing.name.clone(),
            why: missing.why.clone(),
        };
        core.events.append(pass.run, &event).await?;
    }
    Ok(Servers { offered, selection })
}
