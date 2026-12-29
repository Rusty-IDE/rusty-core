//! Providers where the user has a key: OpenRouter, OpenCode, OpenAI, Anthropic, Mistral and servers of the user.
//!
//! All of them work the same way: a list of models at one address, a key in a header, and one of the three data formats. So
//! there is one [`KeyProvider`]. What a provider does differently is in its own file, behind the trait [`Service`].
//!
//! # Known weaknesses
//! - OpenAI, Mistral and servers of the user do not tell everything about their models. Each file says what it guesses.
//! - Only OpenRouter is made to be tried for real, with `tests/real.rs`. The others were tested with recorded answers.

mod anthropic;
mod bridge;
mod mistral;
mod openai;
mod opencode;
mod openrouter;
mod own_server;
mod service;
#[cfg(test)]
mod tests;

pub use own_server::{OwnServer, ServerFormat};

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use self::{
    anthropic::Anthropic,
    bridge::{format_headers, KeyBridge},
    mistral::Mistral,
    openai::OpenAi,
    opencode::OpenCode,
    openrouter::OpenRouter,
    service::{careful, Service},
};
use crate::{
    models::{
        formats::{error, DataFormat},
        HttpModel, Integration, KeyPlace, KeySignIn, ModelList, SignIn, Transport, WireRequest,
    },
    protocol::{
        CredentialName, Credentials, Detail, IntegrationName, Model, ModelError, ModelInfo,
        ModelName,
    },
};

/// A provider where the user has a key. The credential is the key itself.
pub struct KeyProvider {
    name: IntegrationName,
    service: Arc<dyn Service>,
    transport: Arc<dyn Transport>,
    credentials: Arc<dyn Credentials>,
}

impl KeyProvider {
    /// OpenRouter, which passes requests on to many other providers.
    pub fn openrouter(transport: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        Self::new("openrouter", OpenRouter, transport, credentials)
    }

    /// OpenCode Zen, paid by use.
    pub fn opencode_zen(transport: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        Self::new("opencode", OpenCode::Zen, transport, credentials)
    }

    /// OpenCode Go, a subscription with a key.
    pub fn opencode_go(transport: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        Self::new("opencode-go", OpenCode::Go, transport, credentials)
    }

    /// OpenAI with a key. For a ChatGPT subscription, see [`Codex`](crate::models::Codex).
    pub fn openai(transport: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        Self::new("openai", OpenAi, transport, credentials)
    }

    /// Anthropic.
    pub fn anthropic(transport: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        Self::new("anthropic", Anthropic, transport, credentials)
    }

    /// Mistral.
    pub fn mistral(transport: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        Self::new("mistral", Mistral, transport, credentials)
    }

    /// A server of the user, such as Ollama, LM Studio or vLLM, or the address of a company.
    pub fn own_server(
        name: &str,
        server: OwnServer,
        transport: Arc<dyn Transport>,
        credentials: Arc<dyn Credentials>,
    ) -> Self {
        Self::new(name, server, transport, credentials)
    }

    fn new(
        name: &str,
        service: impl Service + 'static,
        transport: Arc<dyn Transport>,
        credentials: Arc<dyn Credentials>,
    ) -> Self {
        Self {
            name: IntegrationName(name.into()),
            service: Arc::new(service),
            transport,
            credentials,
        }
    }

    fn sign_in(&self, format: DataFormat) -> KeySignIn {
        let sign_in = KeySignIn::new(self.credentials.clone(), self.service.key_place(format));
        sign_in.with_headers(self.service.secret_headers())
    }
}

#[async_trait]
impl Integration for KeyProvider {
    fn name(&self) -> &IntegrationName {
        &self.name
    }

    async fn list_models(&self, credential: &CredentialName) -> Result<ModelList, ModelError> {
        let format = self.service.list_format();
        let request = WireRequest {
            url: format!("{}{}", self.service.address(), self.service.list_path()),
            headers: format_headers(format).into_iter().collect(),
            body: None,
            starts_slowly: false,
        };
        let auth = self.sign_in(format).headers(credential).await?;
        let answer = self.transport.fetch(request, &auth).await;
        let answer = answer.map_err(|failure| error(&failure))?;
        let mut listed = entries(&answer)?;
        // The newest first. Without a date, the order stays.
        listed.sort_by_key(|entry| std::cmp::Reverse(entry["created"].as_u64()));
        let models = listed.iter().filter(|entry| entry["id"].is_string());
        Ok(ModelList {
            models: models
                .filter_map(|entry| self.service.read(entry))
                .collect(),
            suggested: None,
        })
    }

    fn unlisted(&self, name: &ModelName) -> ModelInfo {
        let known = self.service.read(&json!({ "id": name.0 }));
        known.unwrap_or_else(|| careful(&name.0))
    }

    fn needs_credential(&self) -> bool {
        self.service.key_place(self.service.list_format()) != KeyPlace::Nowhere
    }

    fn tells_cost(&self) -> bool {
        self.service.tells_cost()
    }

    fn model(
        &self,
        info: ModelInfo,
        credential: CredentialName,
    ) -> Result<Arc<dyn Model>, ModelError> {
        let format =
            DataFormat::saved(&info).or_else(|| DataFormat::saved(&self.unlisted(&info.name)));
        let format = format.unwrap_or(DataFormat::ChatCompletions);
        let bridge = Arc::new(KeyBridge {
            integration: self.name.clone(),
            service: self.service.clone(),
            format,
        });
        let sign_in = Arc::new(self.sign_in(format));
        let model = HttpModel::new(info, bridge, self.transport.clone(), sign_in, credential);
        Ok(Arc::new(model))
    }
}

/// The entries of a list. A few servers send them without anything around them.
fn entries(answer: &Value) -> Result<Vec<Value>, ModelError> {
    let entries = answer["data"].as_array().or_else(|| answer.as_array());
    entries.cloned().ok_or_else(|| {
        ModelError::BadReply(Detail {
            text: "the list of models has an unknown form".into(),
        })
    })
}
