//! One tool of a server.

use std::sync::Arc;

use async_trait::async_trait;
use rmcp::{
    model::{CallToolResponse, CallToolResult, ContentBlock, ResourceContents},
    service::ServiceError,
};
use serde_json::Value;

use super::{connection::Connection, names::tool_name};
use crate::{
    protocol::{Access, RunScope, Timeout, Tool, ToolCall, ToolOutcome, ToolProblem, ToolSpec},
    tools::KeptOutputs,
};

/// Passes calls on to the server, and its answers back.
pub(super) struct McpTool {
    connection: Arc<Connection>,
    /// Its name on the server.
    name: String,
    spec: ToolSpec,
    /// Where the rest of a long answer is kept.
    outputs: Arc<KeptOutputs>,
}

impl McpTool {
    /// The tool as its server describes it.
    pub fn new(
        connection: Arc<Connection>,
        tool: rmcp::model::Tool,
        outputs: Arc<KeptOutputs>,
    ) -> Self {
        let server = connection.server();
        let about = tool.description.unwrap_or_default();
        let spec = ToolSpec {
            name: tool_name(&server.name, &tool.name),
            description: if about.is_empty() {
                format!("The tool {} of the MCP server {}.", tool.name, server.name)
            } else {
                about.into_owned()
            },
            arguments: Value::Object((*tool.input_schema).clone()),
            access: vec![Access::Network],
            extra_access: Vec::new(),
            timeout: Timeout::After(server.answers_within),
            old_names: Vec::new(),
        };
        Self {
            connection,
            name: tool.name.into_owned(),
            spec,
            outputs,
        }
    }
}

#[async_trait]
impl Tool for McpTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    /// The server checks them itself.
    fn check(&self, arguments: &Value) -> Result<(), String> {
        let is_object = arguments.is_object();
        is_object
            .then_some(())
            .ok_or_else(|| "they must be a JSON object".into())
    }

    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome {
        let arguments = call.arguments.as_object().cloned().unwrap_or_default();
        let answer = tokio::select! {
            answer = self.connection.call(&self.name, arguments) => answer,
            () = scope.cancel.cancelled() => return ToolOutcome::Stopped { facts: Vec::new() },
        };
        match answer {
            Ok(CallToolResponse::Complete(result)) => {
                let text = readable(&result);
                let origin = &self.spec.name.0;
                let text = self.outputs.beginning(scope.conversation, origin, &text);
                if result.is_error == Some(true) {
                    return failed(ToolProblem::WorkFailed, text);
                }
                let facts = Vec::new();
                ToolOutcome::Done { text, facts }
            }
            Ok(_) => failed(
                ToolProblem::WorkFailed,
                "The server wants to ask something or to answer later. This app cannot do that. Go on without this tool.",
            ),
            Err(ServiceError::McpError(error)) => failed(
                ToolProblem::WorkFailed,
                format!("The server refused the call: {}", error.message),
            ),
            Err(error) => failed(
                ToolProblem::Interrupted,
                format!(
                    "The connection to the server \"{}\" broke: {error}. Nobody knows whether it did the work. Look whether it \
                     did before you try again. The next message of the user connects again.",
                    self.connection.server().name
                ),
            ),
        }
    }
}

fn failed(problem: ToolProblem, text: impl Into<String>) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text: text.into(),
        facts: Vec::new(),
    }
}

/// An answer as text. Pictures and sounds are only mentioned.
fn readable(result: &CallToolResult) -> String {
    let texts: Vec<_> = result.content.iter().map(text_of).collect();
    if !texts.is_empty() {
        return texts.join("\n");
    }
    let data = result.structured_content.as_ref();
    data.map_or("It answered nothing.".into(), |data| format!("{data:#}"))
}

#[allow(clippy::wildcard_enum_match_arm, reason = "the library may add more")]
fn text_of(part: &ContentBlock) -> String {
    let not_shown = |what: &str, kind: &str| format!("[{what} ({kind}), which cannot be shown]");
    match part {
        ContentBlock::Text(text) => text.text.clone(),
        ContentBlock::Image(image) => not_shown("a picture", &image.mime_type),
        ContentBlock::Audio(audio) => not_shown("a sound", &audio.mime_type),
        ContentBlock::Resource(part) => match &part.resource {
            ResourceContents::TextResourceContents { text, .. } => text.clone(),
            _ => not_shown("a file", "not text"),
        },
        ContentBlock::ResourceLink(link) => format!("[{}: {}]", link.name, link.uri),
        _ => "[something this app does not know]".into(),
    }
}
