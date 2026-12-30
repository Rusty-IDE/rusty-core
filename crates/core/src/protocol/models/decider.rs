//! Choosing between several ways to go on.

use async_trait::async_trait;

use super::ModelRef;
use crate::protocol::Usage;

/// Says which of several ways fits best, for an agent that must not simply take the first one it thought of.
///
/// Every implementation must:
/// - say that more facts are needed when they do not support any way, instead of guessing;
/// - return an error when it has no answer;
/// - send out only the text it was given. The caller has hidden the secrets in it.
///
/// Implementations: [`Jev`](crate::models::Jev), and prepared answers in tests.
#[async_trait]
pub trait Decider: Send + Sync {
    /// Decides, with the model the user has set for it.
    async fn decide(&self, what: &ToDecide, with: &ModelRef) -> Result<Decision, NotDecided>;
}

/// What a decider reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToDecide {
    /// What has to be decided, as a question.
    pub question: String,
    /// What is known about it.
    pub known: String,
    /// The ways to choose from. Only one of them can be right.
    pub ways: Vec<PossibleWay>,
}

/// One way to go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PossibleWay {
    /// A short name. No two ways have the same.
    pub name: String,
    /// When it is the right one.
    pub right_when: String,
}

/// What a decider says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// How likely each way is the right one, in percent. In the order they were given.
    pub likely: Vec<u8>,
    /// Whether it wants to know more first.
    pub needs_facts: bool,
    /// How sure it is, in percent.
    pub certainty: u8,
    /// What deciding used.
    pub usage: Usage,
}

/// Why there is no decision.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NotDecided(pub String);
