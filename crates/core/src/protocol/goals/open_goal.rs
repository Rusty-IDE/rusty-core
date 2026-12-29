//! How far a chat is with a goal.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::protocol::{Fact, MessagePart, UserMessage, WorkspacePath};

/// What the user wants with goals in a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalChoice {
    /// The message of this request is a goal. It replaces the open one.
    Set,
    /// Give up the open one.
    Leave,
}

/// Something that happened to the goal of a chat, as an entry of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalChange {
    /// The next message of the user is a goal.
    Set,
    /// The user gave it up.
    Left,
    /// A reviewer compared the project with it.
    Reviewed(GoalReview),
}

/// What a reviewer found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalReview {
    /// The decision.
    pub verdict: GoalVerdict,
    /// What shows it, and what is missing.
    pub text: String,
}

/// Whether a goal is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoalVerdict {
    /// All of it.
    Done,
    /// Not yet, but nearer than at the review before.
    Nearer,
    /// Not yet, and no nearer than at the review before.
    NotNearer,
    /// Only the user can help now.
    Blocked,
}

/// A goal and what was done for it.
///
/// Like an open workflow it is never saved on its own. It is worked out from the entries of the chat.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OpenGoal {
    /// What the user wrote: first the goal, and then every message and answer since. They may have changed it with one.
    pub said: Vec<String>,
    /// The files that were changed for it. Commands may have changed more.
    pub changed: BTreeSet<WorkspacePath>,
    /// Every review, the latest last.
    pub reviews: Vec<GoalReview>,
    /// How many reviews in a row found nothing nearer, since the user wrote something.
    pub stuck: u32,
}

impl OpenGoal {
    /// Whether there is still something to do.
    pub fn is_open(&self) -> bool {
        self.reviews.last().map(|review| review.verdict) != Some(GoalVerdict::Done)
    }

    /// Takes in a message of the user. One after the goal was reached is about something else.
    pub fn hear(&mut self, message: &UserMessage) {
        if !self.is_open() {
            return;
        }
        let texts = message
            .parts
            .iter()
            .map(|MessagePart::Text(text)| &text[..]);
        self.said.push(texts.collect::<Vec<_>>().join("\n"));
        self.stuck = 0;
    }

    /// Takes in what a tool did.
    pub fn note(&mut self, facts: &[Fact]) {
        if !self.is_open() {
            return;
        }
        for fact in facts {
            if let Fact::FileChanged { path, .. } | Fact::FileDeleted { path } = fact {
                self.changed.insert(path.clone());
            } else if let Fact::UserAnswered { question, answer } = fact {
                self.said
                    .push(format!("{answer}\n(This answers: {question})"));
                self.stuck = 0;
            }
        }
    }

    /// Takes in a review.
    pub fn add(&mut self, review: GoalReview) {
        self.stuck = match review.verdict {
            GoalVerdict::NotNearer => self.stuck + 1,
            GoalVerdict::Done | GoalVerdict::Nearer | GoalVerdict::Blocked => 0,
        };
        self.reviews.push(review);
    }
}
