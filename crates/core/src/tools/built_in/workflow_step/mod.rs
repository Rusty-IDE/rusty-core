//! The tool that ends the steps of a workflow.
//!
//! For a plan, `milestones.rs` adds what a workflow does not need: a review by a second agent, and a point to go back to.

mod arguments;
mod milestones;

use std::{collections::BTreeMap, sync::Arc};

use async_trait::async_trait;
use tokio::sync::Mutex;

use self::{
    arguments::{StepAction, StepArguments},
    milestones::{Milestones, Reviewed},
};
use super::running::{AnsweredCommand, KeptOutputs, PROOF_LIMITS};
use crate::{
    protocol::{
        Access, Action, Approval, ApprovalRequest, Approver, Command, DoneStep, Fact, OpenWorkflow,
        Risk, RunScope, StepEnd, Timeout, ToolName, ToolOutcome, ToolProblem, WorkflowStep,
        WORKFLOW_STEP,
    },
    tools::{Commands, ToolAbout, ToolEnvironment, TypedTool, WorkflowWork},
    workflows::{commands_of, current_step},
};

/// Ends steps, and is the only way to do it. The facts of the chat hold every step that ended, so the next run goes on from
/// there.
pub struct EndStep {
    /// Locked for a whole call, so that two calls cannot end the same step.
    open: Mutex<OpenWorkflow>,
    approver: Arc<dyn Approver>,
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
    /// `None` when it is not a plan.
    milestones: Option<Milestones>,
}

impl EndStep {
    /// Works on this workflow.
    pub fn new(
        work: &WorkflowWork,
        commands: Arc<dyn Commands>,
        environment: &ToolEnvironment,
    ) -> Self {
        let is_plan = work.open.workflow.name.is_plan();
        Self {
            open: Mutex::new(work.open.clone()),
            approver: work.approver.clone(),
            commands,
            outputs: environment.outputs.clone(),
            milestones: is_plan.then(|| Milestones::new(environment)),
        }
    }

    /// Ends a step that is done: checks the values, runs its proofs, has it reviewed when it is a milestone, and asks the
    /// user when the step says so or the review does not come to an end.
    async fn done(
        &self,
        open: &OpenWorkflow,
        step: &WorkflowStep,
        arguments: StepArguments,
        scope: &RunScope,
    ) -> Result<Ended, ToolOutcome> {
        let StepArguments { values, text, .. } = arguments;
        let commands = commands_of(open, &values, PROOF_LIMITS).map_err(not_ended)?;
        let mut facts = Vec::new();
        for command in commands {
            facts.push(self.prove(command, scope).await?);
        }
        let mut end = if facts.is_empty() {
            StepEnd::NotProven
        } else {
            StepEnd::Proven
        };
        let Reviewed {
            review,
            user_decides,
        } = match &self.milestones {
            Some(milestones) => milestones.review(open, step, &text, scope).await?,
            None => Reviewed::default(),
        };
        if step.asks_user || user_decides {
            let report = with_values(&text, &values) + &about_review(review.as_deref());
            let question = question(open, step, end, report);
            self.ask(question, scope).await?;
            if end == StepEnd::NotProven {
                end = StepEnd::Agreed;
            }
        }
        let done = DoneStep {
            report: text,
            review,
            ..DoneStep::new(end, values)
        };
        Ok(Ended { done, facts })
    }

    /// Runs a proof. The fact when it passed, and otherwise what the model reads.
    async fn prove(&self, command: Command, scope: &RunScope) -> Result<Fact, ToolOutcome> {
        let command = AnsweredCommand {
            command,
            commands: self.commands.clone(),
            outputs: self.outputs.clone(),
        };
        let explained = |name: &str, text: &str| {
            format!(
                "The step is not done yet, because `{name}` did not pass:\n{text}\n\nCorrect the cause and report the step \
                 again. When something is only not ready yet, such as a build on a server, wait for it with a command that \
                 waits. When the command itself is wrong, tell the user."
            )
        };
        command.must_pass(explained, scope).await
    }

    async fn ask(&self, action: Action, scope: &RunScope) -> Result<(), ToolOutcome> {
        let request = ApprovalRequest {
            call: scope.call.clone(),
            action,
            risk: Risk::Normal,
            grant: None,
        };
        let answer = self.approver.approve(request, scope).await;
        if scope.cancel.is_cancelled() {
            return Err(ToolOutcome::Stopped { facts: Vec::new() });
        }
        let Approval::Refused(why) = answer else {
            return Ok(());
        };
        let why = why.map_or_else(String::new, |why| format!(" The reason: {}.", why.0));
        Err(ToolOutcome::Failed {
            problem: ToolProblem::Refused,
            text: format!(
                "The user did not agree, so the step is still open.{why} Do what they want changed and report the step \
                 again. When you do not know what that is, use \"wait\" and ask."
            ),
            facts: Vec::new(),
        })
    }
}

#[async_trait]
impl TypedTool for EndStep {
    type Arguments = StepArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName(WORKFLOW_STEP.into()),
            description: "Reports the current step of the workflow. The next step opens only through this. Do the steps in \
                          order, and nothing that belongs to a later one. How you reach what a step asks for is up to you: \
                          when something unexpected comes up, solve it, or ask when it is the user's decision. What the \
                          user says in the chat counts more than the text of the workflow. The core runs the commands that \
                          prove a step, so do not run them only for that."
                .into(),
            access: vec![Access::KeepNotes, Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: StepArguments, scope: &RunScope) -> ToolOutcome {
        let mut open = self.open.lock().await;
        let Some(step) = open.current() else {
            return not_ended("Every step of the workflow is done already.".into());
        };
        let number = open.done.len() + 1;
        if arguments.step != number {
            let title = &step.title;
            return not_ended(format!("The current step is {number}, \"{title}\"."));
        }
        if arguments.text.trim().is_empty() {
            return not_ended("The text is empty.".into());
        }
        let ended = match arguments.action {
            StepAction::Wait => return waits(),
            StepAction::Done => self.done(&open, step, arguments, scope).await,
            StepAction::Skip => {
                let why = arguments.text;
                let question = question(&open, step, StepEnd::Skipped, why.clone());
                let asked = self.ask(question, scope).await;
                asked.map(|()| Ended::skipped(why))
            }
        };
        let Ended {
            mut done,
            mut facts,
        } = match ended {
            Ok(ended) => ended,
            Err(outcome) => return outcome,
        };
        if let Some(milestones) = &self.milestones {
            done.point = milestones.end().await;
        }
        open.done.push(done.clone());
        facts.push(Fact::WorkflowStepEnded(done));
        let text = current_step(&open);
        ToolOutcome::Done { text, facts }
    }
}

/// A step that ended, and what happened on the way.
struct Ended {
    done: DoneStep,
    facts: Vec<Fact>,
}

impl Ended {
    fn skipped(why: String) -> Self {
        let done = DoneStep {
            report: why,
            ..DoneStep::new(StepEnd::Skipped, BTreeMap::new())
        };
        let facts = Vec::new();
        Self { done, facts }
    }
}

fn question(open: &OpenWorkflow, step: &WorkflowStep, end: StepEnd, report: String) -> Action {
    Action::EndStep {
        workflow: open.workflow.title.clone(),
        step: step.title.clone(),
        end,
        report,
    }
}

fn about_review(review: Option<&str>) -> String {
    review.map_or_else(String::new, |review| format!("\n\nThe review: {review}"))
}

fn with_values(report: &str, values: &BTreeMap<String, String>) -> String {
    let lines = values
        .iter()
        .map(|(name, value)| format!("\n{name}: {value}"));
    std::iter::once(report.to_owned()).chain(lines).collect()
}

fn waits() -> ToolOutcome {
    ToolOutcome::Done {
        text: "The step stays open. End your turn now with your question to the user.".into(),
        facts: vec![Fact::WorkflowWaits],
    }
}

fn not_ended(text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::BadArguments,
        text: format!("Nothing changed. {text}"),
        facts: Vec::new(),
    }
}
