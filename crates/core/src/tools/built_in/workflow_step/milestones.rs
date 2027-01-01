//! What a milestone of a plan needs besides its proofs.

use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

use crate::{
    goals::understood,
    protocol::{
        GoalVerdict, OpenWorkflow, PointId, RunScope, SubAgents, ToolOutcome, ToolProblem,
        WorkflowStep,
    },
    tools::{OpenChanges, ToolEnvironment},
    workflows::{milestone_review, Milestone},
};

/// How often the review sends the agent back. After that the user decides, because two agents may never agree.
const MOST_SENT_BACK: u32 = 3;

/// Reviews milestones, and keeps the files at the end of each.
///
/// Every milestone gets a second agent and not only the whole plan, because the next ones build on it. Hours later a mistake
/// costs much more.
pub(super) struct Milestones {
    sub_agents: Arc<dyn SubAgents>,
    changes: OpenChanges,
    /// How often the current milestone was sent back. Begins again with each run, which the user started.
    sent_back: AtomicU32,
}

/// What a review brought.
#[derive(Default)]
pub(super) struct Reviewed {
    /// What the reviewer said, or why there was no review.
    pub review: Option<String>,
    /// Whether the user has to agree, because the reviewer still does not.
    pub user_decides: bool,
}

impl Milestones {
    pub fn new(environment: &ToolEnvironment) -> Self {
        Self {
            sub_agents: environment.sub_agents.clone(),
            changes: environment.workspace.changes.clone(),
            sent_back: AtomicU32::new(0),
        }
    }

    /// Has a second agent look at a milestone whose commands passed. Fails with what the model reads when something is
    /// missing.
    ///
    /// A reviewer that cannot work does not stop the plan: the commands did pass, and the report says that nobody looked.
    pub async fn review(
        &self,
        plan: &OpenWorkflow,
        step: &WorkflowStep,
        report: &str,
        scope: &RunScope,
    ) -> Result<Reviewed, ToolOutcome> {
        let last_point = plan.done.iter().rev().find_map(|done| done.point);
        let changed = self.changes.since(last_point).await;
        let task = milestone_review(&Milestone {
            plan,
            step,
            report,
            changed: changed.as_deref(),
        });
        let review = understood(self.sub_agents.review(task, scope).await);
        if scope.cancel.is_cancelled() {
            return Err(ToolOutcome::Stopped { facts: Vec::new() });
        }
        let (text, is_done) = match review {
            Ok(review) => (review.text, review.verdict == GoalVerdict::Done),
            Err(why) => (format!("There was none, because {}", why.0), true),
        };
        let is_last = self.sent_back.load(Ordering::Relaxed) + 1 >= MOST_SENT_BACK;
        if is_done || is_last {
            return Ok(Reviewed {
                review: Some(text),
                user_decides: !is_done,
            });
        }
        self.sent_back.fetch_add(1, Ordering::Relaxed);
        Err(sent_back(&text))
    }

    /// A milestone is behind the agent.
    pub async fn end(&self) -> Option<PointId> {
        self.sent_back.store(0, Ordering::Relaxed);
        self.changes.take_point().await
    }
}

fn sent_back(review: &str) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::WorkFailed,
        text: format!(
            "The commands passed, but the milestone is not done yet. Another agent looked at the project and found this:\n{review}\n\n\
             Look at each point yourself. Correct what is right, and report the milestone again. When a point is wrong, say so in \
             your report and name the place that shows it."
        ),
        facts: Vec::new(),
    }
}
