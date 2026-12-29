//! Sends requests to providers.

use std::time::Duration;

use async_trait::async_trait;

use crate::models::AuthHeaders;
use crate::protocol::{Detail, ModelError, RunScope, Secret};

/// Sends requests.
///
/// Every implementation must:
/// - give the status and body of a failed request;
/// - limit the time between two pieces, not only until the first;
/// - follow no redirect, because that could send a credential elsewhere.
///
/// Implementations: [`Http`](crate::models::Http), and recorded replies for tests.
#[async_trait]
pub trait Transport: Send + Sync {
    /// Sends a request to a model and waits for the answer to begin.
    async fn send(
        &self,
        request: WireRequest,
        auth: &AuthHeaders,
        scope: &RunScope,
    ) -> Result<Box<dyn WireFrames>, WireFailure>;

    /// Sends a short request that belongs to no run, such as for the list of models, and gives the whole answer.
    async fn fetch(
        &self,
        request: WireRequest,
        auth: &AuthHeaders,
    ) -> Result<serde_json::Value, WireFailure>;

    /// Sends a form that holds secrets, such as to renew a sign-in, and gives the answer as a secret. The body of
    /// a failure is left empty, because it may repeat what was sent.
    async fn exchange(&self, url: &str, form: Vec<(String, Secret)>)
        -> Result<Secret, WireFailure>;
}

/// The answer of a provider, piece by piece.
#[async_trait]
pub trait WireFrames: Send {
    /// The next piece, or `None` after the last one.
    async fn next(&mut self) -> Option<Result<WireFrame, WireFailure>>;
}

/// A request in the provider's own form. Holds no credential, so it may be logged.
#[derive(Debug, Clone, PartialEq)]
pub struct WireRequest {
    /// Where to send it.
    pub url: String,
    /// Extra headers, without those of the sign-in.
    pub headers: Vec<(String, String)>,
    /// The body. Without one, the request only reads.
    pub body: Option<serde_json::Value>,
    /// Whether to wait longer than usual for the start of the answer, such as while a computer loads a model.
    pub starts_slowly: bool,
}

/// One piece of a provider's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireFrame {
    /// The kind of event, when the provider names it.
    pub event: Option<String>,
    /// The data, as sent.
    pub data: String,
}

/// A request that failed before a complete answer arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireFailure {
    /// The provider answered with an error.
    Status {
        /// The HTTP status.
        status: u16,
        /// How long the provider asks us to wait.
        retry_after: Option<Duration>,
        /// What it said.
        body: String,
    },
    /// The connection failed or ended early.
    Connection(String),
    /// Nothing arrived for too long.
    TimedOut,
    /// The run was cancelled.
    Cancelled,
}

/// How much of a provider's error the user sees.
const LONGEST_DETAIL: usize = 1_000;

impl WireFailure {
    /// The same failure without what the provider said.
    pub fn without_body(self) -> Self {
        match self {
            Self::Status {
                status,
                retry_after,
                ..
            } => Self::Status {
                status,
                retry_after,
                body: String::new(),
            },
            other @ (Self::Connection(_) | Self::TimedOut | Self::Cancelled) => other,
        }
    }

    /// What it means with any provider. A bridge first looks for what only its provider says.
    pub fn as_model_error(&self) -> ModelError {
        let detail = |text: &str| Detail {
            text: text.chars().take(LONGEST_DETAIL).collect(),
        };
        match self {
            Self::Status { status: 401, .. } => ModelError::SignInNeeded,
            Self::Status {
                status: 429,
                retry_after,
                ..
            } => ModelError::RateLimited {
                retry_after: *retry_after,
            },
            Self::Status { status, body, .. } => {
                let detail = detail(&format!("HTTP {status}: {body}"));
                if *status == 408 || *status >= 500 {
                    ModelError::Temporary(detail)
                } else {
                    ModelError::BadRequest(detail)
                }
            }
            Self::Connection(why) => {
                ModelError::Temporary(detail(&format!("the connection failed: {why}")))
            }
            Self::TimedOut => ModelError::Temporary(detail("no answer for too long")),
            Self::Cancelled => ModelError::Cancelled,
        }
    }
}
