//! The one interface for every model.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::protocol::{Effort, ModelInput, ModelName, Reply, RunScope, Timestamp, Tokens};

/// A model that can be asked.
///
/// The loop uses only this and never knows which provider it has.
///
/// Every implementation must:
/// - send events to `scope.live` that together equal the returned [`Reply`];
/// - return an error when the reply ends early, never a shorter reply;
/// - when the run is cancelled after something has arrived, return that part with `StopReason::Stopped`, without
///   tool calls, because none of them will run;
/// - return broken tool arguments as part of the reply, not as an error.
///
/// Implementations: `HttpModel`, the wrappers `Retrying` and `Shielded`, and a fake for tests.
#[async_trait]
pub trait Model: Send + Sync {
    /// Describes the model. The same for its whole life.
    fn info(&self) -> &ModelInfo;

    /// Sends the input and waits for the complete reply.
    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError>;
}

/// What the core needs to know about a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// Its name.
    pub name: ModelName,
    /// Its name for people.
    pub label: String,
    /// How much it can read and write in one call.
    pub context_window: Tokens,
    /// How much it can write in one call.
    pub max_output: Tokens,
    /// What it can do.
    pub can: Abilities,
    /// How much thinking can be asked for. Empty when it cannot be chosen.
    pub efforts: Vec<Effort>,
    /// How the integration reaches it, in the integration's own words. Nobody else reads it.
    pub route: Option<String>,
}

/// A model, and how sure we are about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundModel {
    /// The provider lists it.
    Listed(ModelInfo),
    /// It is not on the list, or there is no list. Its limits and abilities are assumed.
    Assumed(ModelInfo),
}

impl FoundModel {
    /// What is known or assumed.
    pub fn info(&self) -> &ModelInfo {
        match self {
            Self::Listed(info) | Self::Assumed(info) => info,
        }
    }
}

/// What a model can do. Each is a general ability, never the name of a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Abilities {
    /// Use the tools we offer.
    pub use_tools: bool,
    /// Ask for several tools in one reply.
    pub use_several_tools: bool,
    /// Think before answering.
    pub think: bool,
    /// Answer in a given JSON form.
    pub answer_in_json: bool,
    /// See pictures. One that cannot is told that they were left out.
    #[serde(default)]
    pub see_pictures: bool,
    /// Run tools of its own that we do not control. The gatekeeper refuses such a model.
    pub run_own_tools: bool,
}

/// Outside text about a problem, for people. It never contains a secret and is never used to decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    /// The text.
    pub text: String,
}

/// A model could not answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    /// The credential is missing or no longer valid.
    #[error("sign-in needed")]
    SignInNeeded,
    /// Too many requests. Trying again later helps.
    #[error("too many requests")]
    RateLimited {
        /// How long the provider asks us to wait.
        retry_after: Option<Duration>,
    },
    /// The limit of the provider is reached, such as that of a subscription. Waiting is too long for a run.
    #[error("the limit of the provider is reached")]
    UsedUp {
        /// When it starts again, if the provider says so.
        until: Option<Timestamp>,
    },
    /// The input is too long for the model.
    #[error("the input does not fit the model")]
    WindowFull {
        /// The real limit, when the provider names it. The bridge reads it from the provider's error.
        limit: Option<Tokens>,
    },
    /// The connection or provider failed. Trying again may help.
    #[error("temporary problem: {}", .0.text)]
    Temporary(Detail),
    /// This account cannot use the model. The app can show the models it can use.
    #[error("the model is not available: {}", .0.text)]
    ModelNotAvailable(Detail),
    /// The provider does not accept the request. Trying again does not help.
    #[error("the request was not accepted: {}", .0.text)]
    BadRequest(Detail),
    /// The provider's answer cannot be understood.
    #[error("the reply cannot be read: {}", .0.text)]
    BadReply(Detail),
    /// The input holds a secret and the policy is to block it.
    #[error("not sent, because it contains a secret: {}", .0.text)]
    Blocked(Detail),
    /// The run was cancelled before anything arrived.
    #[error("cancelled")]
    Cancelled,
}
