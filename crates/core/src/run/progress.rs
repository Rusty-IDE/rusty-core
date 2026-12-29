//! What a run remembers while it works.

use std::time::Duration;

use super::{watcher::Watcher, Inbox, ROUNDS, ROUNDS_WITH_PROGRESS};
use crate::protocol::{
    CheckName, Fact, GoalReview, JobId, JobInfo, OpenGoal, OpenWorkflow, RunPass, Timestamp,
    TooLong, ToolName, ToolOutcome, Usage, UserMessage,
};

/// How often an input may be refused as too long before the run fails: the first time, and after 3 shorter ones.
const MOST_REFUSED: u8 = 4;

/// How many unusable replies in a row make the run fail.
const MOST_BAD_REPLIES: u8 = 2;

/// Everything a run remembers. Gone when the run ends; the saved events tell the story afterwards.
pub(super) struct RunState {
    /// The rules. Never change.
    pub pass: RunPass,
    pub progress: Progress,
    pub used: Used,
    pub inbox: Inbox,
    pub watcher: Watcher,
}

/// What the run used so far, for its limits.
#[derive(Debug, Clone)]
pub(super) struct Used {
    pub started: Timestamp,
    /// How long the run was paused. It does not count.
    pub paused: Duration,
    pub turns: u32,
    pub tool_calls: u32,
    /// All models together, those for summaries and tools included.
    pub models: Usage,
}

impl Used {
    pub fn new(started: Timestamp) -> Self {
        Self {
            started,
            paused: Duration::ZERO,
            turns: 0,
            tool_calls: 0,
            models: Usage::default(),
        }
    }
}

/// Where the run is.
#[derive(Debug, Clone, Default)]
pub(super) struct Progress {
    /// What the user asked, messages sent during the run included.
    pub requests: Vec<UserMessage>,
    /// Everything that happened, for the finish checks.
    pub facts: Vec<Fact>,
    /// The tools of skills that the model has now.
    pub skill_tools: Vec<ToolName>,
    /// The workflow it works on, as it is now.
    pub workflow: Option<OpenWorkflow>,
    /// The goal it works on, as it is now.
    goal: Option<OpenGoal>,
    /// What the model said last. The final answer in the end.
    pub answer: String,
    /// Set after the provider refused an input as too long, until one is accepted.
    pub too_long: Option<TooLong>,
    refused: u8,
    bad_replies: u8,
    rounds: u32,
    /// The finish checks that did not pass and sent the agent back.
    sent_back: Vec<CheckName>,
    /// How many facts there were at the last round.
    facts_at_last_round: usize,
    /// The newest job that was reported. Jobs are numbered in the order they start.
    last_job: Option<JobId>,
}

impl Progress {
    pub fn new(request: UserMessage, pass: &RunPass) -> Self {
        let skills = pass.context.skills.as_ref();
        let mut progress = Self {
            skill_tools: skills.map_or_else(Vec::new, |skills| skills.tools.clone()),
            workflow: pass.workflow.clone(),
            goal: pass.goal.clone(),
            ..Self::default()
        };
        progress.hear(request);
        progress
    }

    /// Notes a message of the user.
    pub fn hear(&mut self, message: UserMessage) {
        if let Some(goal) = &mut self.goal {
            goal.hear(&message);
        }
        self.requests.push(message);
    }

    /// The goal, unless it is reached.
    pub fn open_goal(&self) -> Option<&OpenGoal> {
        self.goal.as_ref().filter(|goal| goal.is_open())
    }

    /// Whether this finish check sent the agent back already.
    pub fn was_sent_back_by(&self, check: &CheckName) -> bool {
        self.sent_back.contains(check)
    }

    /// Notes a review of the goal, and begins the rounds of the finish checks again. Says how many reviews in a row found
    /// nothing nearer.
    pub fn reviewed(&mut self, review: GoalReview) -> u32 {
        self.rounds = 0;
        self.sent_back.clear();
        let Some(goal) = &mut self.goal else {
            return 0;
        };
        goal.add(review);
        goal.stuck
    }

    /// Notes what a tool did. Tools change only when a skill opens that has some, so that going back to one without does
    /// not make the provider read everything again.
    pub fn add_facts(&mut self, outcome: &ToolOutcome) {
        for fact in outcome.facts() {
            if let Fact::SkillOpened { tools, .. } = fact {
                if !tools.is_empty() {
                    self.skill_tools.clone_from(tools);
                }
            } else if let (Fact::WorkflowStepEnded(step), Some(open)) = (fact, &mut self.workflow) {
                open.done.push(step.clone());
            }
        }
        if let Some(goal) = &mut self.goal {
            goal.note(outcome.facts());
        }
        self.facts.extend_from_slice(outcome.facts());
    }

    /// Notes that the input was too long. Says whether a shorter one may be sent.
    pub fn input_refused(&mut self, how: TooLong) -> bool {
        self.too_long = Some(how);
        self.refused += 1;
        self.refused < MOST_REFUSED
    }

    pub fn input_accepted(&mut self) {
        self.too_long = None;
        self.refused = 0;
    }

    /// Notes a reply that was cut off or empty. Says whether the model may try again.
    pub fn bad_reply(&mut self) -> bool {
        self.bad_replies += 1;
        self.bad_replies < MOST_BAD_REPLIES
    }

    /// Takes in what the model said. It goes on with a reply that was cut off, and replaces any other.
    pub fn said(&mut self, text: &str) {
        if self.bad_replies == 0 {
            self.answer.clear();
        }
        self.answer.push_str(text);
    }

    pub fn good_reply(&mut self) {
        self.bad_replies = 0;
    }

    /// Begins another round after these finish checks did not pass. Says no when there were enough.
    pub fn another_round(&mut self, because: &[CheckName]) -> bool {
        let since = &self.facts[self.facts_at_last_round..];
        let is_change =
            |fact: &Fact| matches!(fact, Fact::FileChanged { .. } | Fact::FileDeleted { .. });
        let most = if since.iter().any(is_change) {
            ROUNDS + ROUNDS_WITH_PROGRESS
        } else {
            ROUNDS
        };
        if self.rounds >= most {
            return false;
        }
        self.rounds += 1;
        self.sent_back.extend_from_slice(because);
        self.facts_at_last_round = self.facts.len();
        true
    }

    /// The jobs among these that were not reported before.
    pub fn new_jobs(&mut self, running: Vec<JobInfo>) -> Vec<JobInfo> {
        let last = self.last_job.map_or(0, |job| job.0);
        let new: Vec<_> = running
            .into_iter()
            .filter(|info| info.job.0 > last)
            .collect();
        self.last_job = new
            .iter()
            .map(|info| info.job)
            .max_by_key(|job| job.0)
            .or(self.last_job);
        new
    }
}
