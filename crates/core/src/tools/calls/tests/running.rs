//! How a call runs and ends. Time is simulated, so no test waits.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use tokio::time::Instant;

use super::fake_tool::{allow, reader, Work};
use crate::{
    protocol::{
        Access, CallId, RunScope, Timeout, ToolCall, ToolName, ToolOutcome, ToolProblem,
        ToolRunner, STOP_GRACE,
    },
    test_support::run_scope,
    tools::{ToolAbout, Toolbox, Typed, TypedTool},
};

const LIMIT: Duration = Duration::from_secs(60);

/// The arguments of [`Careless`], without `deny_unknown_fields`.
#[derive(Deserialize, JsonSchema)]
pub struct AnyArguments {}

/// A tool whose author forgot the rule about unknown fields.
pub struct Careless;

#[async_trait]
impl TypedTool for Careless {
    type Arguments = AnyArguments;

    fn about(&self) -> ToolAbout {
        reader("careless").about
    }

    async fn run(&self, _: AnyArguments, _: &RunScope) -> ToolOutcome {
        ToolOutcome::Stopped { facts: Vec::new() }
    }
}

async fn run(work: Work, timeout: Timeout, scope: &RunScope) -> ToolOutcome {
    let mut tool = reader("tool");
    tool.work = work;
    tool.about.timeout = timeout;
    let rules = [allow("tool", &[Access::RunCommands])];
    let toolbox = Toolbox::new(vec![Arc::new(Typed::new(tool))], &rules).expect("one tool");
    toolbox.run(call("tool"), scope).await
}

fn call(tool: &str) -> ToolCall {
    let arguments = json!({ "path": "a.rs" });
    ToolCall {
        call: CallId("call-1".into()),
        tool: ToolName(tool.into()),
        arguments,
    }
}

fn problem(outcome: &ToolOutcome) -> Option<ToolProblem> {
    match outcome {
        ToolOutcome::Failed { problem, .. } => Some(*problem),
        ToolOutcome::Done { .. } | ToolOutcome::Stopped { .. } => None,
    }
}

#[tokio::test]
async fn a_tool_that_does_not_say_that_it_starts_commands_cannot() {
    let told = |access: Vec<Access>, extra_access: Vec<Access>| async {
        let mut tool = reader("tool");
        (tool.about.access, tool.about.extra_access) = (access, extra_access);
        let rules = [allow("tool", &[])];
        let toolbox = Toolbox::new(vec![Arc::new(Typed::new(tool))], &rules).expect("one tool");
        match toolbox.run(call("tool"), &run_scope()).await {
            ToolOutcome::Done { text, .. } => text.ends_with("[RunCommands]"),
            ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. } => panic!("it works"),
        }
    };
    let (read, run) = (vec![Access::ReadFiles], vec![Access::RunCommands]);
    assert!(told(read.clone(), vec![]).await);
    assert!(!told(run.clone(), vec![]).await);
    assert!(!told(read, run).await);
}

#[tokio::test]
async fn a_tool_is_told_its_call_and_what_it_has_to_do_without() {
    let outcome = run(Work::TellScope, Timeout::None, &run_scope()).await;
    let text = "a.rs Some(CallId(\"call-1\")) [RunCommands]".into();
    assert_eq!(
        outcome,
        ToolOutcome::Done {
            text,
            facts: Vec::new()
        }
    );
}

#[tokio::test]
async fn a_call_that_was_never_allowed_does_not_run() {
    let toolbox = Toolbox::new(vec![Arc::new(Typed::new(reader("tool")))], &[]).expect("one tool");
    for name in ["tool", "missing"] {
        let outcome = toolbox.run(call(name), &run_scope()).await;
        assert_eq!(problem(&outcome), Some(ToolProblem::Refused));
    }
}

#[tokio::test(start_paused = true)]
async fn a_tool_out_of_time_is_stopped_and_the_run_goes_on() {
    let (scope, start) = (run_scope(), Instant::now());
    let outcome = run(Work::UntilStopped, Timeout::After(LIMIT), &scope).await;
    assert_eq!(problem(&outcome), Some(ToolProblem::TimedOut));
    assert_eq!(start.elapsed().as_secs(), LIMIT.as_secs());
    assert!(!scope.cancel.is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn stopping_the_run_stops_its_tools() {
    let scope = run_scope();
    scope.cancel.cancel();
    let outcome = run(Work::UntilStopped, Timeout::None, &scope).await;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: Vec::new() });
}

#[tokio::test(start_paused = true)]
async fn a_tool_that_does_not_stop_is_cut_off() {
    let start = Instant::now();
    let outcome = run(Work::IgnoreStop, Timeout::After(LIMIT), &run_scope()).await;
    assert_eq!(problem(&outcome), Some(ToolProblem::Interrupted));
    assert_eq!(start.elapsed().as_secs(), (LIMIT + STOP_GRACE).as_secs());
}

#[tokio::test]
async fn a_tool_that_crashes_fails_only_its_call() {
    let outcome = run(Work::Crash, Timeout::None, &run_scope()).await;
    assert_eq!(problem(&outcome), Some(ToolProblem::Internal));
}
