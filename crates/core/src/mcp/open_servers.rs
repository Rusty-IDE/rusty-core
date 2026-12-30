//! The servers that are connected, for all runs of a project.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use futures::future::join_all;

use super::{
    connection::{Connection, Settings},
    mcp_tool::McpTool,
};
use crate::{
    protocol::{
        Credentials, McpRule, McpServer, McpTools, OfferedTool, Reason, Ruling, Tool, ToolRule,
    },
    tools::{KeptOutputs, WorkspaceFolder},
};

/// The place of one server. Whoever holds it connects, and a second run waits instead of starting the program twice.
type Place = Arc<tokio::sync::Mutex<Option<Arc<Connection>>>>;

/// The open connections, by the name of the server. The front door has the only one.
#[derive(Default)]
pub(crate) struct OpenServers {
    places: Mutex<HashMap<String, Place>>,
}

/// What connecting needs.
pub(crate) struct Surroundings<'a> {
    pub credentials: &'a dyn Credentials,
    pub workspace: &'a WorkspaceFolder,
    pub outputs: &'a Arc<KeptOutputs>,
}

/// What the servers of a run offer.
#[derive(Default)]
pub(crate) struct Offered {
    /// Always in the same order, because the provider's cache depends on it.
    pub tools: Vec<Arc<dyn Tool>>,
    /// One for each tool, as the pass wants it.
    pub rules: Vec<ToolRule>,
    /// The servers that do not work now.
    pub missing: Vec<MissingServer>,
}

/// A server that does not work now.
pub(crate) struct MissingServer {
    pub name: String,
    pub why: Reason,
}

impl OpenServers {
    /// Connects to every server the pass allows, all at the same time, and asks for their tools.
    pub async fn offer(&self, rules: &[McpRule], around: &Surroundings<'_>) -> Offered {
        let allowed = rules
            .iter()
            .filter(|rule| !matches!(rule.tools, McpTools::Refused(_)));
        let reached =
            allowed.map(|rule| async move { (rule, self.reach(&rule.server, around).await) });
        let mut offered = Offered::default();
        let mut names = HashSet::new();
        for (rule, reached) in join_all(reached).await {
            let (connection, mut tools) = match reached {
                Ok(reached) => reached,
                Err(why) => {
                    let name = rule.server.name.clone();
                    let why = Reason(why);
                    offered.missing.push(MissingServer { name, why });
                    continue;
                }
            };
            tools.sort_by(|one, other| one.name.cmp(&other.name));
            for tool in tools {
                let ruling = ruling(&tool, &rule.tools);
                let tool = McpTool::new(connection.clone(), tool, around.outputs.clone());
                let name = tool.spec().name.clone();
                // A second one with the same name could never be called.
                if names.insert(name.clone()) {
                    offered.rules.push(ToolRule { tool: name, ruling });
                    offered.tools.push(Arc::new(tool));
                }
            }
        }
        offered
    }

    /// What this server offers, without a run. The connection stays open for the next one.
    pub async fn look(
        &self,
        server: &McpServer,
        around: &Surroundings<'_>,
    ) -> Result<Vec<OfferedTool>, Reason> {
        let (_, tools) = self.reach(server, around).await.map_err(Reason)?;
        let tools = tools.into_iter().map(|tool| OfferedTool {
            only_reads: only_reads(&tool),
            name: tool.name.into(),
            about: tool.description.unwrap_or_default().into(),
        });
        Ok(tools.collect())
    }

    /// Lets go of a server. It ends when the last run that uses it is over.
    pub fn close(&self, server: &str) {
        self.places().remove(server);
    }

    /// The connection to a server and its tools. One that broke, or has other settings now, is opened again.
    async fn reach(
        &self,
        server: &McpServer,
        around: &Surroundings<'_>,
    ) -> Result<(Arc<Connection>, Vec<rmcp::model::Tool>), String> {
        let mut secrets = Vec::new();
        for (name, credential) in &server.credentials {
            let secret = around.credentials.get(credential).await;
            secrets.push((name.clone(), secret.map_err(|error| error.to_string())?));
        }
        let place = self.place(&server.name);
        let server = server.clone();
        let settings = Settings { server, secrets };
        let mut open = place.lock().await;
        if let Some(known) = open.as_ref().filter(|known| known.is_for(&settings)) {
            if let Ok(tools) = known.tools().await {
                return Ok((known.clone(), tools));
            }
        }
        *open = None;
        let start =
            |program: &str, arguments: &[String]| around.workspace.program(program, arguments);
        let connection = Arc::new(Connection::open(settings, start).await?);
        let tools = connection.tools().await?;
        *open = Some(connection.clone());
        Ok((connection, tools))
    }

    /// The connection to a server that was reached.
    #[cfg(test)]
    pub(super) async fn connection(&self, server: &str) -> Arc<Connection> {
        let place = self.place(server);
        let open = place.lock().await;
        open.clone().expect("it is open")
    }

    fn place(&self, server: &str) -> Place {
        self.places().entry(server.to_owned()).or_default().clone()
    }

    fn places(&self) -> MutexGuard<'_, HashMap<String, Place>> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One that does not say that it only reads counts as writing.
fn only_reads(tool: &rmcp::model::Tool) -> bool {
    let about = tool.annotations.as_ref();
    about.and_then(|about| about.read_only_hint) == Some(true)
}

/// Whether a run may use a tool.
fn ruling(tool: &rmcp::model::Tool, allowed: &McpTools) -> Ruling {
    match allowed {
        McpTools::All => Ruling::Allowed {
            without: Vec::new(),
        },
        McpTools::OnlyReading if only_reads(tool) => Ruling::Allowed {
            without: Vec::new(),
        },
        McpTools::OnlyReading => Ruling::Refused(Reason::new(
            "this run may only use tools of the server that just read",
        )),
        McpTools::Refused(why) => Ruling::Refused(why.clone()),
    }
}
