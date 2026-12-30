//! How much of a subscription is used. Only some providers tell, today Copilot and Codex.

use async_trait::async_trait;

use crate::protocol::{CredentialName, ModelError, Timestamp};

/// Tells how much of a subscription is used.
///
/// Every implementation must:
/// - leave a number out when the provider does not give it, never guess it;
/// - use no part of the quota by asking, or say so in its documentation.
///
/// Implementations: the integrations whose provider tells.
#[async_trait]
pub trait QuotaSource: Send + Sync {
    /// Asks the provider.
    async fn quota(&self, credential: &CredentialName) -> Result<Quota, ModelError>;
}

/// How much of a subscription is used.
#[derive(Debug, Clone, PartialEq)]
pub struct Quota {
    /// The name of the subscription.
    pub subscription: Option<String>,
    /// Each limit that applies.
    pub limits: Vec<QuotaLimit>,
}

/// One limit of a subscription, such as the requests of a month.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuotaLimit {
    /// What it limits, for people.
    pub label: String,
    /// How much is used, from 0 to 100, or more when extra use is allowed.
    pub used_percent: Option<f64>,
    /// How much is left of it, in what the provider counts, such as requests.
    pub left: Option<f64>,
    /// How much there is of it in all.
    pub total: Option<f64>,
    /// How much was used beyond it. `None` when the provider does not allow that, or does not tell.
    pub extra_used: Option<f64>,
    /// Whether it never ends. The other numbers say nothing then.
    pub is_unlimited: bool,
    /// When it starts again.
    pub resets_at: Option<Timestamp>,
}
