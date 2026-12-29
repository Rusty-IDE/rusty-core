//! Models of a GitHub Copilot subscription.
//!
//! Everything is asked at the same web addresses that GitHub's Copilot program uses. That program itself is not needed.
//! Its models use three data formats: Claude the one of Anthropic, newer GPT models the Responses format, and the rest
//! Chat Completions. The list of models says which.
//!
//! # Known weaknesses
//! - GitHub does not describe these addresses, so they can change without notice.
//! - It follows the old core, which works every day. Signing in was tried for real with this code, the models not yet.
//!   `tests/real.rs` does both.

mod addresses;
mod bridge;
mod data_format;
mod login;
mod models;
mod old_sign_in;
mod quota;
mod sign_in;
#[cfg(test)]
mod tests;

pub use old_sign_in::{OldCopilotSignIn, RenewedSignIn, COPILOT_KEYCHAIN};

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use self::{
    addresses::Addresses, bridge::CopilotBridge, data_format::format_of, login::CopilotLogin,
    sign_in::CopilotTokens,
};
use super::super::{
    HttpModel, Integration, Login, ModelList, Quota, QuotaSource, SignIn, TokenSignIn, Transport,
    WireRequest,
};
use crate::protocol::{
    AskedBy, Clock, CredentialName, Credentials, IntegrationName, Model, ModelError, ModelInfo,
    ModelName,
};

const NAME: &str = "copilot";

/// GitHub Copilot.
pub struct Copilot {
    name: IntegrationName,
    addresses: Addresses,
    transport: Arc<dyn Transport>,
    sign_in: Arc<dyn SignIn>,
    login: CopilotLogin,
}

impl Copilot {
    /// `host` is where the user signs in: `github.com`, or the address of a company, such as `mine.ghe.com`. Others are
    /// refused, because the sign-in would be sent there.
    ///
    /// `client` is the public name of the app at GitHub. The credential comes from [`Integration::login`], or from the old
    /// core with [`OldCopilotSignIn`].
    pub fn new(
        host: &str,
        client: &str,
        transport: Arc<dyn Transport>,
        credentials: Arc<dyn Credentials>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ModelError> {
        let addresses = Addresses::of(host)?;
        let tokens = Box::new(CopilotTokens::new(&addresses));
        let login = CopilotLogin::new(
            &addresses,
            client,
            transport.clone(),
            credentials.clone(),
            clock.clone(),
        );
        let sign_in = TokenSignIn::new(tokens, credentials, transport.clone(), clock);
        Ok(Self {
            name: IntegrationName(NAME.into()),
            addresses,
            transport,
            sign_in: Arc::new(sign_in),
            login,
        })
    }

    async fn ask(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        credential: &CredentialName,
    ) -> Result<Value, ModelError> {
        let request = WireRequest {
            url,
            headers,
            body: None,
            starts_slowly: false,
        };
        let auth = self.sign_in.headers(credential).await?;
        let answer = self.transport.fetch(request, &auth).await;
        answer.map_err(|failure| bridge::explained(&failure))
    }
}

/// GitHub wants to know which program asks. Without the first one it offers only old models.
fn headers() -> Vec<(String, String)> {
    let headers = [
        ("copilot-integration-id", "copilot-developer-cli"),
        ("user-agent", "rusty-harness/0.2"),
    ];
    let owned = headers.map(|(name, value)| (name.into(), value.into()));
    owned.into()
}

/// The same for the address of the models, which has versions of its own. GitHub's other addresses refuse them.
///
/// Some subscriptions pay for each message of the user, but not for what the agent asks after it.
fn model_headers(asked_by: AskedBy) -> Vec<(String, String)> {
    let mut headers = headers();
    let asked_by = match asked_by {
        AskedBy::User => "user",
        AskedBy::Agent => "agent",
    };
    headers.extend([
        ("x-github-api-version".into(), "2026-06-01".into()),
        ("openai-intent".into(), "conversation-edits".into()),
        ("x-initiator".into(), asked_by.into()),
    ]);
    headers
}

#[async_trait]
impl Integration for Copilot {
    fn name(&self) -> &IntegrationName {
        &self.name
    }

    async fn list_models(&self, credential: &CredentialName) -> Result<ModelList, ModelError> {
        let url = format!("{}/models", self.addresses.models);
        let headers = model_headers(AskedBy::Agent);
        models::read(&self.ask(url, headers, credential).await?)
    }

    fn unlisted(&self, name: &ModelName) -> ModelInfo {
        models::assumed(name)
    }

    fn model(
        &self,
        info: ModelInfo,
        credential: CredentialName,
    ) -> Result<Arc<dyn Model>, ModelError> {
        let bridge = Arc::new(CopilotBridge {
            integration: self.name.clone(),
            address: self.addresses.models.clone(),
            format: format_of(&info),
        });
        let (transport, sign_in) = (self.transport.clone(), self.sign_in.clone());
        let model = HttpModel::new(info, bridge, transport, sign_in, credential);
        Ok(Arc::new(model))
    }

    fn quota(&self) -> Option<&dyn QuotaSource> {
        Some(self)
    }

    fn login(&self) -> Option<&dyn Login> {
        Some(&self.login)
    }
}

#[async_trait]
impl QuotaSource for Copilot {
    async fn quota(&self, credential: &CredentialName) -> Result<Quota, ModelError> {
        let url = format!("{}/copilot_internal/user", self.addresses.account);
        Ok(quota::read(&self.ask(url, headers(), credential).await?))
    }
}
