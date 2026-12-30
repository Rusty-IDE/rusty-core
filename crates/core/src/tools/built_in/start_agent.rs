//! The tool that gives a part of the work to another agent.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    protocol::{
        Access, AgentAnswer, RunOutcome, RunScope, SubAgents, Timeout, ToolName, ToolOutcome,
        ToolProblem, START_AGENT,
    },
    tools::{ToolAbout, TypedTool},
};

/// Starts sub-agents that read and search.
pub struct StartAgent(pub Arc<dyn SubAgents>);

/// What it should find out.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartArguments {
    /// The whole task, since it sees nothing of this conversation: what to find out, what you know already with paths and
    /// names, where to look, and what the answer must contain.
    task: String,
}

#[async_trait]
impl TypedTool for StartAgent {
    type Arguments = StartArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName(START_AGENT.into()),
            description: "Gives a question to another agent, waits, and returns its answer. It can read, search and look things \
                          up, but not change files or run commands. What it reads does not fill this conversation. Use it for \
                          a broad question that needs many files, or for several independent questions: start one for each in \
                          the same reply, and they work at the same time. Do not use it for a few files, which you read \
                          faster yourself. Its answer can be wrong or incomplete, so look yourself at the places that your \
                          work depends on."
                .into(),
            access: vec![Access::StartAgents],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, StartArguments { task }: StartArguments, scope: &RunScope) -> ToolOutcome {
        if task.trim().is_empty() {
            let text = "The task is empty. Say what the agent should find out.";
            return failed(ToolProblem::BadArguments, text.into());
        }
        match self.0.run(task, scope).await {
            Ok(answer) => result(answer, scope),
            Err(problem) => failed(
                ToolProblem::Refused,
                format!("The agent could not start: {problem} Do the work yourself."),
            ),
        }
    }
}

fn result(AgentAnswer { outcome, text }: AgentAnswer, scope: &RunScope) -> ToolOutcome {
    let why = match outcome {
        RunOutcome::Completed { .. } if text.trim().is_empty() => "it gave no answer".into(),
        RunOutcome::Completed { .. } => {
            return ToolOutcome::Done {
                text,
                facts: Vec::new(),
            }
        }
        RunOutcome::Cancelled if scope.cancel.is_cancelled() => {
            return ToolOutcome::Stopped { facts: Vec::new() }
        }
        RunOutcome::Cancelled => "the user stopped it".into(),
        RunOutcome::LimitReached(why)
        | RunOutcome::Stopped(why)
        | RunOutcome::UsedUp { why, .. }
        | RunOutcome::Failed(why) => why.0,
        RunOutcome::Interrupted => "it broke off".into(),
    };
    let last = match text.trim() {
        "" => "It said nothing before.".into(),
        said => format!("The last it said:\n{said}"),
    };
    failed(
        ToolProblem::WorkFailed,
        format!("The agent did not finish: {why}. {last}\n\nDo the rest yourself, or give it to an agent in smaller parts."),
    )
}

fn failed(problem: ToolProblem, text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}
