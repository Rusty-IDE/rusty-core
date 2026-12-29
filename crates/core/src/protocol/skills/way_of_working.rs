//! Ways of working: which skills a kind of request needs, and in which order.

use crate::protocol::SkillName;

/// How to go about one kind of request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayOfWorking {
    /// The kind of request, in the words of the user.
    pub request: String,
    /// What to do, in order. Empty when it needs no skill.
    pub steps: Vec<Step>,
}

/// One step of a way of working.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Open this skill.
    Open(SkillName),
    /// Open this skill when the work needs it. The model decides.
    OpenIfNeeded(SkillName),
    /// Show the user the result, and wait for their answer.
    AskUser,
}
