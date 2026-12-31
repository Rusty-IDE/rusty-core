//! Runs a tool as the toolbox does.

use std::sync::Arc;

use serde_json::Value;

use crate::{
    protocol::{
        CallDecision, CallId, Fact, Model, Ruling, RunScope, ToolArguments, ToolCallRequest,
        ToolName, ToolOutcome, ToolProblem, ToolRule, ToolRunner,
    },
    test_support::{fake_model::FakeModel, run_scope},
    tools::{
        built_in::{built_in_tools::file_tools, checking::AfterChanges},
        calls::Toolbox,
        DiskFiles, Files, SmallModel,
    },
};

/// The four tools with everything allowed.
pub fn tools(files: &DiskFiles, small_model: Option<Arc<FakeModel>>) -> Toolbox {
    tools_on(&(Arc::new(files.clone()) as Arc<dyn Files>), small_model)
}

pub fn tools_on(files: &Arc<dyn Files>, small_model: Option<Arc<FakeModel>>) -> Toolbox {
    let after = AfterChanges::new(files.clone(), None);
    let small_model = small_model.map(|model| -> Arc<dyn Model> { model });
    let small_model = SmallModel {
        reading: small_model.clone(),
        searching: small_model,
        ..SmallModel::default()
    };
    let tools = file_tools(files, &small_model, after);
    let allowed = [
        "read_file",
        "list_files",
        "search_codebase",
        "apply_changes",
    ]
    .map(|name| ToolRule {
        tool: ToolName(name.into()),
        ruling: Ruling::Allowed {
            without: Vec::new(),
        },
    });
    Toolbox::new(tools, &allowed).expect("the names differ")
}

/// Calls a tool. Arguments that are not accepted fail the test.
pub async fn call(tools: &Toolbox, name: &str, arguments: Value) -> ToolOutcome {
    call_in(tools, name, arguments, &run_scope()).await
}

pub async fn call_in(
    tools: &Toolbox,
    name: &str,
    arguments: Value,
    scope: &RunScope,
) -> ToolOutcome {
    let request = ToolCallRequest {
        call: CallId("call-1".into()),
        name: name.into(),
        arguments: ToolArguments::Json(arguments),
    };
    match tools.decide(&request, &[]) {
        CallDecision::Run(call) => tools.run(call, scope).await,
        CallDecision::Refuse(refusal) => panic!("refused: {}", refusal.text),
    }
}

/// What the model reads after a call that worked, and what happened.
pub fn done(outcome: ToolOutcome) -> (String, Vec<Fact>) {
    match outcome {
        ToolOutcome::Done { text, facts } => (text, facts),
        other @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => {
            panic!("it did not work: {other:?}")
        }
    }
}

/// What the model reads after a call that failed.
pub fn failed(outcome: ToolOutcome) -> (ToolProblem, String) {
    match outcome {
        ToolOutcome::Failed {
            problem,
            text,
            facts,
        } => {
            assert_eq!(facts, [], "a failed call did nothing");
            (problem, text)
        }
        other @ (ToolOutcome::Done { .. } | ToolOutcome::Stopped { .. }) => {
            panic!("it did not fail: {other:?}")
        }
    }
}
