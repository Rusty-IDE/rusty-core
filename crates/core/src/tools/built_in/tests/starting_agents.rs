//! What the model reads about another agent.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;

use super::support::{done, failed};
use crate::{
    protocol::{
        AgentAnswer, AgentNotStarted, CallId, Reason, RunOutcome, RunScope, SubAgents, Tool,
        ToolCall, ToolName, ToolOutcome, ToolProblem,
    },
    test_support::run_scope,
    tools::{built_in::start_agent::StartAgent, Typed},
};

/// Every agent gives this answer.
struct Answers(Result<AgentAnswer, AgentNotStarted>);

#[async_trait]
impl SubAgents for Answers {
    async fn run(&self, _: String, _: &RunScope) -> Result<AgentAnswer, AgentNotStarted> {
        self.0.clone()
    }
}

async fn ask(answer: Result<AgentAnswer, AgentNotStarted>, scope: &RunScope) -> ToolOutcome {
    ask_to("Find it.", answer, scope).await
}

async fn ask_to(
    task: &str,
    answer: Result<AgentAnswer, AgentNotStarted>,
    scope: &RunScope,
) -> ToolOutcome {
    let call = ToolCall {
        call: CallId("call-1".into()),
        tool: ToolName("start_agent".into()),
        arguments: json!({ "task": task }),
    };
    let tool = Typed::new(StartAgent(Arc::new(Answers(answer))));
    tool.run(call, scope).await
}

fn ended(outcome: RunOutcome, text: &str) -> Result<AgentAnswer, AgentNotStarted> {
    let text = text.into();
    Ok(AgentAnswer { outcome, text })
}

fn completed() -> RunOutcome {
    let not_passed = Vec::new();
    RunOutcome::Completed { not_passed }
}

#[tokio::test]
async fn an_answer_is_passed_on_as_it_is() {
    let outcome = ask(ended(completed(), "In a.rs:3."), &run_scope()).await;
    assert_eq!(done(outcome), ("In a.rs:3.".into(), Vec::new()));
}

#[tokio::test]
async fn the_model_reads_why_there_is_no_answer_and_what_was_said_before() {
    let limit = RunOutcome::LimitReached(Reason::new("the limit of 40 turns is reached"));
    let table = [
        (
            ended(limit, "It is in a.rs."),
            "the limit of 40 turns is reached. The last it said:\nIt is in a.rs.",
        ),
        (
            ended(RunOutcome::Failed(Reason::new("no net")), ""),
            "no net. It said nothing before.",
        ),
        (ended(completed(), " "), "it gave no answer"),
        (ended(RunOutcome::Cancelled, ""), "the user stopped it"),
    ];
    for (answer, expected) in table {
        let (problem, text) = failed(ask(answer, &run_scope()).await);
        assert_eq!(problem, ToolProblem::WorkFailed);
        assert!(text.contains(expected), "{text}");
    }
    let refused = Err(AgentNotStarted(Reason::new("Sign in first.")));
    let (problem, text) = failed(ask(refused, &run_scope()).await);
    assert_eq!(problem, ToolProblem::Refused);
    assert!(text.contains("Sign in first."), "{text}");
}

#[tokio::test]
async fn an_empty_task_is_not_given_to_anybody() {
    let outcome = ask_to(" ", ended(completed(), "done"), &run_scope()).await;
    assert_eq!(failed(outcome).0, ToolProblem::BadArguments);
}

#[tokio::test]
async fn it_is_stopped_with_the_run() {
    let scope = run_scope();
    scope.cancel.cancel();
    let outcome = ask(ended(RunOutcome::Cancelled, "half"), &scope).await;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: Vec::new() });
}
