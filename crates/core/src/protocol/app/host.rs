//! What each app provides: a way to ask the user, and the credentials.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::protocol::{Approval, ApprovalRequest, CredentialName, RunScope};

/// Asks the user questions. Tools receive only this part of the [`Host`], so a tool can ask a question but never
/// approve its own actions.
///
/// Every implementation must:
/// - treat a closed window or a lost connection as no answer;
/// - withdraw an open question when the run is cancelled;
/// - return the same `can_answer` for the whole run.
#[async_trait]
pub trait AskUser: Send + Sync {
    /// Whether someone can answer. Without anyone, question tools are not offered and "ask first" means
    /// refused.
    fn can_answer(&self) -> bool;

    /// Asks a question and waits. `None` means there was no answer.
    async fn ask(&self, question: Question, scope: &RunScope) -> Option<Answer>;
}

/// The app's way to reach its user.
///
/// Every implementation must:
/// - treat a closed window or a lost connection as a refused approval;
/// - withdraw an open request when the run is cancelled;
/// - answer at once with `AnsweredBy::AutoMode` while the user has Auto mode on, also a request that is already
///   waiting. Auto mode is not part of the pass, because it can be switched during a run. It answers what the pass
///   asks and never changes what the pass refuses. It never answers when
///   [`Action::is_for_the_user_alone`](crate::protocol::Action::is_for_the_user_alone); such an answer counts as a
///   refusal.
///
/// Only the core's [`Approver`](crate::protocol::Approver) calls `approve`. It remembers and saves the answers, so an app does
/// not have to.
///
/// Implementations: the IDE, the daemon, and one for apps without a user.
#[async_trait]
pub trait Host: AskUser {
    /// Shows what would be done, why and how risky it is, and waits for an answer.
    async fn approve(&self, request: &ApprovalRequest, scope: &RunScope) -> ApprovalAnswer;
}

/// Whether something may be done, and who said so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalAnswer {
    /// The answer.
    pub approval: Approval,
    /// Who gave it.
    pub by: AnsweredBy,
}

/// A question for the user, with answers the agent worked out itself. The user may always write another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// What is asked.
    pub text: String,
    /// The answer the agent would pick. Auto mode takes it. A field of its own, so there is always exactly
    /// one.
    pub recommended: AnswerOption,
    /// The other answers.
    pub others: Vec<AnswerOption>,
}

/// An answer the user can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerOption {
    /// The complete answer, usable as it is.
    pub label: String,
    /// Its consequences, or why it is recommended.
    pub explanation: Option<String>,
}

/// What was answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The label that was picked, or the user's own text.
    pub text: String,
    /// Who answered. The model is told, so it does not take Auto mode's answer for the user's wish.
    pub by: AnsweredBy,
}

/// Who answered a question or a request for approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnsweredBy {
    /// The user.
    User,
    /// The app, because the user turned on Auto mode.
    AutoMode,
}

/// Gives models and search services their credentials.
///
/// Separate from [`Host`], so that only those who sign a request receive it and a tool cannot ask.
///
/// Every implementation must:
/// - look the secret up at each call, so a changed one is used at once;
/// - keep what `replace` saves in the same safe place, all of it or nothing.
#[async_trait]
pub trait Credentials: Send + Sync {
    /// The secret with this name.
    async fn get(&self, name: &CredentialName) -> Result<Secret, CredentialError>;

    /// Saves a secret, in place of the old one when there is one.
    async fn replace(&self, name: &CredentialName, secret: Secret) -> Result<(), CredentialError>;
}

/// A credential's value: a key, or for some sign-ins several tokens in one text. It cannot be saved or
/// printed, and is cleared from memory when dropped.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wraps a secret value.
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    /// The value itself. Use it only to sign a request.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

/// A credential could not be given.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CredentialError {
    /// Nothing is stored under this name.
    #[error("there is no credential {0:?}")]
    Missing(CredentialName),
    /// The user has to sign in again.
    #[error("sign-in needed for {0:?}")]
    SignInNeeded(CredentialName),
    /// The place where credentials are kept did not work.
    #[error("credentials are not available: {0}")]
    Unavailable(String),
}
