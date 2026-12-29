//! Runs the web tools as a run does.

use std::sync::Arc;

use serde_json::Value;

use crate::{
    protocol::{
        CallDecision, CallId, Ruling, RunScope, ToolArguments, ToolCallRequest, ToolOutcome,
        ToolProblem, ToolRule, ToolRunner,
    },
    tools::{Toolbox, Typed, TypedTool},
};

/// Calls a tool. Arguments that are not accepted fail the test.
pub async fn call<T: TypedTool + 'static>(
    tool: T,
    arguments: Value,
    scope: &RunScope,
) -> ToolOutcome {
    let name = tool.about().name;
    let rule = ToolRule {
        tool: name.clone(),
        ruling: Ruling::Allowed {
            without: Vec::new(),
        },
    };
    let toolbox = Toolbox::new(vec![Arc::new(Typed::new(tool))], &[rule]).expect("one tool");
    let request = ToolCallRequest {
        call: CallId("call-1".into()),
        name: name.0,
        arguments: ToolArguments::Json(arguments),
    };
    match toolbox.decide(&request, &[]) {
        CallDecision::Run(call) => toolbox.run(call, scope).await,
        CallDecision::Refuse(refusal) => panic!("refused: {}", refusal.text),
    }
}

/// What the model reads after a call that worked.
pub fn done(outcome: ToolOutcome) -> String {
    match outcome {
        ToolOutcome::Done { text, .. } => text,
        other @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => panic!("{other:?}"),
    }
}

/// What the model reads after a call that failed.
pub fn failed(outcome: ToolOutcome) -> (ToolProblem, String) {
    match outcome {
        ToolOutcome::Failed { problem, text, .. } => (problem, text),
        other @ (ToolOutcome::Done { .. } | ToolOutcome::Stopped { .. }) => panic!("{other:?}"),
    }
}
