//! Hidden thinking that goes back to the model.

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::pieces::bad_reply;
use crate::protocol::{IntegrationName, ModelError, ModelInfo, ModelName, ProviderData, Reply};

/// Who the thinking belongs to. No other model can read it.
#[derive(Clone)]
pub struct Owner {
    integration: IntegrationName,
    model: ModelName,
}

/// What is saved with a reply. `T` is the form of the format.
#[derive(Serialize, Deserialize)]
struct Kept<T> {
    model: ModelName,
    thinking: T,
}

impl Owner {
    /// This model of this integration.
    pub fn new(integration: &IntegrationName, info: &ModelInfo) -> Self {
        Self {
            integration: integration.clone(),
            model: info.name.clone(),
        }
    }

    /// Makes it ready to be saved with the reply.
    pub fn keep<T: Serialize>(self, thinking: T) -> Result<ProviderData, ModelError> {
        let model = self.model;
        let data = serde_json::to_value(Kept { model, thinking });
        Ok(ProviderData {
            integration: self.integration,
            data: data.map_err(|error| bad_reply(&error))?,
        })
    }

    /// What was kept of a reply, when it belongs to this model and has this form.
    pub fn kept<T: DeserializeOwned>(&self, reply: &Reply) -> Option<T> {
        let data = reply.keep.as_ref()?;
        let kept: Kept<T> = serde_json::from_value(data.data.clone()).ok()?;
        let is_ours = data.integration == self.integration && kept.model == self.model;
        is_ours.then_some(kept.thinking)
    }
}
