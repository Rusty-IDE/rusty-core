//! Why a run could not start.

use std::fmt::Display;

use crate::{
    protocol::{Reason, Rejection, RunId, StoreError},
    session::LeaseError,
};

/// A run could not start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartError {
    /// The gatekeeper refused. The reasons are for the user.
    #[error("the request was refused: {0:?}")]
    Rejected(Rejection),
    /// Another run uses the conversation. Send the message to that run instead.
    #[error("the conversation is used by another run")]
    ConversationInUse {
        /// That run.
        by: RunId,
    },
    /// Something the core needs did not work.
    #[error("the run cannot start: {}", .0.0)]
    Unavailable(Reason),
}

impl StartError {
    /// Something did not work, and this is why.
    pub(super) fn because(problem: impl Display) -> Self {
        Self::Unavailable(Reason::new(problem.to_string()))
    }
}

impl From<StoreError> for StartError {
    fn from(problem: StoreError) -> Self {
        Self::because(problem)
    }
}

impl From<LeaseError> for StartError {
    fn from(problem: LeaseError) -> Self {
        match problem {
            LeaseError::InUse { by } => Self::ConversationInUse { by },
            LeaseError::Lost | LeaseError::Store(_) => Self::because(problem),
        }
    }
}
