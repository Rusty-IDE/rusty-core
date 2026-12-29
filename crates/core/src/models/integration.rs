//! A provider of models.

use std::sync::Arc;

use async_trait::async_trait;

use super::{Login, QuotaSource};
use crate::protocol::{CredentialName, IntegrationName, Model, ModelError, ModelInfo, ModelName};

/// Knows one provider: its address, its sign-in, its models and which data format each model uses.
///
/// A new provider is a new implementation of this trait and nothing else. Settings only it understands go into
/// its own constructor.
///
/// # Special behaviour
/// Something only some providers offer gets a trait of its own and an `Option` method here that returns `None`
/// by default, as [`Integration::quota`] does. The others do not change, and an app shows it only where it
/// exists. What only affects how a request is written stays inside the bridge and needs nothing here.
///
/// Every implementation must:
/// - create a model without using the network;
/// - ask for the credential only when a call is made;
/// - give a careful guess for a limit the provider does not tell.
///
/// Implementations: one per provider, in `integrations`.
#[async_trait]
pub trait Integration: Send + Sync {
    /// Its name.
    fn name(&self) -> &IntegrationName;

    /// Asks the provider which models this account can use. [`ModelCatalog`](super::ModelCatalog) remembers the
    /// answer, so an implementation does not. A provider without such a list returns the models it knows.
    async fn list_models(&self, credential: &CredentialName) -> Result<ModelList, ModelError>;

    /// What to assume about a model that is not on the list. The user may still choose it, and the provider
    /// decides whether it works.
    fn unlisted(&self, name: &ModelName) -> ModelInfo;

    /// Creates one of its models, with the bridge for the data format that model uses.
    fn model(
        &self,
        info: ModelInfo,
        credential: CredentialName,
    ) -> Result<Arc<dyn Model>, ModelError>;

    /// Whether it wants a credential. Only a server of the user may work without one.
    fn needs_credential(&self) -> bool {
        true
    }

    /// Whether a reply says what it cost. Without that a cost limit cannot work.
    fn tells_cost(&self) -> bool {
        false
    }

    /// How much of the subscription is used, when the provider tells.
    fn quota(&self) -> Option<&dyn QuotaSource> {
        None
    }

    /// How the user signs in, when the core can do that. Otherwise the app saves the credential, such as a key.
    fn login(&self) -> Option<&dyn Login> {
        None
    }
}

/// The models an account can use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelList {
    /// The models, in the order to show them.
    pub models: Vec<ModelInfo>,
    /// The one the provider suggests, if any.
    pub suggested: Option<ModelName>,
}
