//! A project whose servers are open.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use tempfile::TempDir;

use crate::{
    mcp::{Offered, OpenServers, Surroundings},
    protocol::{
        CallId, McpRule, McpServer, McpTools, Tool, ToolCall, ToolName, ToolOutcome, ToolProblem,
    },
    test_support::{fake_provider::FakeCredentials, new_folder, run_scope},
    tools::{KeptOutputs, WorkspaceFolder},
};

pub struct Bench {
    pub folder: TempDir,
    pub servers: OpenServers,
    pub credentials: FakeCredentials,
    workspace: WorkspaceFolder,
    outputs: Arc<KeptOutputs>,
}

pub fn bench() -> Bench {
    let folder = new_folder();
    Bench {
        servers: OpenServers::default(),
        credentials: FakeCredentials::holding("secret-1"),
        workspace: WorkspaceFolder::new(folder.path(), None).expect("the folder exists"),
        outputs: Arc::default(),
        folder,
    }
}

impl Bench {
    /// What these servers offer to a run that may use these of their tools.
    pub async fn offer(&self, servers: &[McpServer], tools: McpTools) -> Offered {
        let rule = |server: &McpServer| McpRule {
            server: server.clone(),
            tools: tools.clone(),
        };
        let rules: Vec<_> = servers.iter().map(rule).collect();
        let around = Surroundings {
            credentials: &self.credentials,
            workspace: &self.workspace,
            outputs: &self.outputs,
        };
        self.servers.offer(&rules, &around).await
    }

    /// The programs that were started, by their number.
    pub fn started(&self) -> Vec<String> {
        let started = std::fs::read_to_string(self.folder.path().join("started"));
        started
            .unwrap_or_default()
            .lines()
            .map(Into::into)
            .collect()
    }
}

pub fn names(offered: &Offered) -> Vec<&str> {
    let tools = offered.tools.iter();
    tools.map(|tool| tool.spec().name.0.as_str()).collect()
}

pub fn a_call() -> ToolCall {
    ToolCall {
        call: CallId("1".into()),
        tool: ToolName("any".into()),
        arguments: json!({}),
    }
}

pub async fn call(tool: &Arc<dyn Tool>) -> ToolOutcome {
    let scope = run_scope();
    let done = tool.run(a_call(), &scope);
    let done = tokio::time::timeout(Duration::from_secs(10), done).await;
    done.expect("it answers")
}

pub fn text(outcome: ToolOutcome) -> (Option<ToolProblem>, String) {
    match outcome {
        ToolOutcome::Done { text, .. } => (None, text),
        ToolOutcome::Failed { problem, text, .. } => (Some(problem), text),
        ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
    }
}
