//! Models of a ChatGPT subscription.
//!
//! Everything is asked at the same web address that OpenAI's Codex program uses. That program itself is not needed.
//!
//! # Known weaknesses
//! OpenAI does not describe this address, so it can change without notice.

mod bridge;
mod models;
mod quota;
mod sign_in;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use async_trait::async_trait;

use self::{bridge::CodexBridge, sign_in::CodexTokens};
use super::super::{
    HttpModel, Integration, ModelList, Quota, QuotaSource, SignIn, TokenSignIn, Transport,
    WireRequest,
};
use crate::protocol::{
    Clock, CredentialName, Credentials, IntegrationName, Model, ModelError, ModelInfo, ModelName,
};

const NAME: &str = "codex";
const ADDRESS: &str = "https://chatgpt.com/backend-api";

/// The Codex version we behave like. OpenAI lists only the models that this version can use, so raise it when a new model
/// is missing.
const VERSION: &str = "0.174.0";

/// OpenAI's Codex, with a ChatGPT subscription.
pub struct Codex {
    name: IntegrationName,
    transport: Arc<dyn Transport>,
    sign_in: Arc<dyn SignIn>,
}

impl Codex {
    /// The credential is the text of the `auth.json` that signing in to Codex writes.
    pub fn new(
        transport: Arc<dyn Transport>,
        credentials: Arc<dyn Credentials>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let tokens = Box::new(CodexTokens);
        let sign_in = TokenSignIn::new(tokens, credentials, transport.clone(), clock);
        Self {
            name: IntegrationName(NAME.into()),
            transport,
            sign_in: Arc::new(sign_in),
        }
    }

    async fn ask(
        &self,
        path: &str,
        credential: &CredentialName,
    ) -> Result<serde_json::Value, ModelError> {
        let request = WireRequest {
            url: format!("{ADDRESS}{path}"),
            headers: headers(),
            body: None,
            starts_slowly: false,
        };
        let auth = self.sign_in.headers(credential).await?;
        let answer = self.transport.fetch(request, &auth).await;
        answer.map_err(|failure| failure.as_model_error())
    }
}

/// OpenAI wants to know which program asks.
fn headers() -> Vec<(String, String)> {
    vec![("originator".into(), "rusty-harness".into())]
}

#[async_trait]
impl Integration for Codex {
    fn name(&self) -> &IntegrationName {
        &self.name
    }

    async fn list_models(&self, credential: &CredentialName) -> Result<ModelList, ModelError> {
        let path = format!("/codex/models?client_version={VERSION}");
        models::read(&self.ask(&path, credential).await?)
    }

    fn unlisted(&self, name: &ModelName) -> ModelInfo {
        models::assumed(name)
    }

    fn model(
        &self,
        info: ModelInfo,
        credential: CredentialName,
    ) -> Result<Arc<dyn Model>, ModelError> {
        let bridge = Arc::new(CodexBridge::new(self.name.clone()));
        let (transport, sign_in) = (self.transport.clone(), self.sign_in.clone());
        let model = HttpModel::new(info, bridge, transport, sign_in, credential);
        Ok(Arc::new(model))
    }

    fn quota(&self) -> Option<&dyn QuotaSource> {
        Some(self)
    }
}

#[async_trait]
impl QuotaSource for Codex {
    async fn quota(&self, credential: &CredentialName) -> Result<Quota, ModelError> {
        Ok(quota::read(&self.ask("/wham/usage", credential).await?))
    }
}
