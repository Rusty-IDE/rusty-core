//! Rates how hard the work is when a request says Auto. Optional: a core without a rater works with models the user
//! picks.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::protocol::{ModelRef, Reason, Usage};

/// Says how hard the work of a request is. The core then takes the model the user has set for that level.
///
/// Every implementation must:
/// - never see the names of the user's models, so that it cannot prefer one;
/// - return an error when it has no answer, and never guess one;
/// - send out only the text it was given. The caller has hidden the secrets in it.
///
/// Implementations: [`Jev`](crate::models::Jev), and prepared answers in tests.
#[async_trait]
pub trait WorkRater: Send + Sync {
    /// Rates the request, with the model the user has set for rating.
    async fn rate(&self, work: &WorkToRate, with: &ModelRef) -> Result<Rating, NotRated>;
}

/// What a rater reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkToRate {
    /// What was said last in the chat, in short. A request such as "Build it" says nothing without it.
    pub earlier: Vec<String>,
    /// The request itself.
    pub request: String,
}

/// How hard the work is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rating {
    /// The most likely level.
    pub level: Level,
    /// The next likely one.
    pub second: Level,
    /// How sure the rater is of `level`, in percent.
    pub certainty: u8,
    /// What rating used.
    pub usage: Usage,
}

/// Why there is no rating, for the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NotRated(pub String);

/// Whether a request may say Auto. An app offers Auto only when it is possible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoChoice {
    /// There is a rater, and the user is signed in to it.
    Possible,
    /// The user picks a model, and a request for Auto is refused.
    NotSetUp,
}

/// How capable a model has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Questions, explanations and small edits.
    Light,
    /// Usual work: a feature or a fix across a few files.
    Standard,
    /// Hard, open work: design, large refactors, subtle bugs.
    Heavy,
}

impl Level {
    /// Every level, the lowest first.
    pub const ALL: [Self; 3] = [Self::Light, Self::Standard, Self::Heavy];

    /// Its name in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Standard => "standard",
            Self::Heavy => "heavy",
        }
    }

    /// The next higher one, if there is one.
    pub fn higher(self) -> Self {
        match self {
            Self::Light => Self::Standard,
            Self::Standard | Self::Heavy => Self::Heavy,
        }
    }
}

/// The model that was picked, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPick {
    /// The model.
    pub model: ModelRef,
    /// The level it was picked for.
    pub level: Level,
    /// Why, and how sure the rater was.
    pub reason: Reason,
    /// What rating used.
    pub usage: Usage,
}
