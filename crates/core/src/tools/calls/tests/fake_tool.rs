//! A tool that does what a test asks of it.

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::{
    protocol::{
        Access, CallId, Ruling, RunScope, Timeout, ToolArguments, ToolCallRequest, ToolName,
        ToolOutcome, ToolRule,
    },
    tools::{ToolAbout, TypedTool},
};

/// Arguments with everything that can go wrong in them.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arguments {
    /// The file.
    pub path: String,
    /// The first line.
    #[expect(dead_code, reason = "only whether it can be read matters")]
    pub from: Option<u32>,
}

/// What the tool does when it runs.
#[derive(Clone, Copy)]
pub enum Work {
    /// Ends at once and says what its scope was.
    TellScope,
    /// Runs until it is told to stop.
    UntilStopped,
    /// Never ends.
    IgnoreStop,
    /// Has a bug.
    Crash,
}

pub struct FakeTool {
    pub about: ToolAbout,
    pub work: Work,
}

#[async_trait]
impl TypedTool for FakeTool {
    type Arguments = Arguments;

    fn about(&self) -> ToolAbout {
        self.about.clone()
    }

    async fn run(&self, arguments: Arguments, scope: &RunScope) -> ToolOutcome {
        match self.work {
            Work::TellScope => ToolOutcome::Done {
                text: format!("{} {:?} {:?}", arguments.path, scope.call, scope.without),
                facts: Vec::new(),
            },
            Work::UntilStopped => {
                scope.cancel.cancelled().await;
                ToolOutcome::Stopped { facts: Vec::new() }
            }
            Work::IgnoreStop => std::future::pending().await,
            Work::Crash => panic!("a bug in the tool"),
        }
    }
}

/// A tool that only reads files.
pub fn reader(name: &str) -> FakeTool {
    let about = ToolAbout {
        name: ToolName(name.into()),
        description: String::new(),
        access: vec![Access::ReadFiles],
        extra_access: Vec::new(),
        timeout: Timeout::None,
        old_names: Vec::new(),
    };
    FakeTool {
        about,
        work: Work::TellScope,
    }
}

pub fn allow(name: &str, without: &[Access]) -> ToolRule {
    let ruling = Ruling::Allowed {
        without: without.to_vec(),
    };
    ToolRule {
        tool: ToolName(name.into()),
        ruling,
    }
}

pub fn request(name: &str, arguments: ToolArguments) -> ToolCallRequest {
    ToolCallRequest {
        call: CallId("call-1".into()),
        name: name.into(),
        arguments,
    }
}

pub fn good_arguments() -> ToolArguments {
    ToolArguments::Json(json!({ "path": "a.rs" }))
}
