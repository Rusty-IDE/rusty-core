//! Signing in to GitHub.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;

use super::{addresses::Addresses, headers, sign_in::CopilotTokens};
use crate::{
    models::{
        text_in, DeviceLogin, Login, LoginError, LoginStep, TokenKind, Transport, WireRequest,
    },
    protocol::{Clock, CredentialError, CredentialName, Credentials, ModelError, Secret},
};

/// What the app may do: only see who the user is. That is enough for the models.
const SCOPE: &str = "read:user";

/// Signs in with a code on GitHub's page.
pub struct CopilotLogin {
    device: DeviceLogin,
    tokens: CopilotTokens,
    /// Tells whose token it is.
    account: String,
    transport: Arc<dyn Transport>,
    credentials: Arc<dyn Credentials>,
    clock: Arc<dyn Clock>,
}

impl CopilotLogin {
    /// `client` is the public name of our app at GitHub.
    pub fn new(
        addresses: &Addresses,
        client: &str,
        transport: Arc<dyn Transport>,
        credentials: Arc<dyn Credentials>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let host = &addresses.host;
        Self {
            device: DeviceLogin {
                codes: format!("https://{host}/login/device/code"),
                tokens: addresses.tokens.clone(),
                pages: format!("https://{host}/"),
                client: client.into(),
                scope: SCOPE.into(),
            },
            tokens: CopilotTokens::new(addresses),
            account: format!("{}/user", addresses.account),
            transport,
            credentials,
            clock,
        }
    }
}

#[async_trait]
impl Login for CopilotLogin {
    async fn sign_in(
        &self,
        credential: &CredentialName,
        show: &(dyn Fn(LoginStep) + Send + Sync),
    ) -> Result<String, LoginError> {
        let new = self.device.tokens(self.transport.as_ref(), show).await?;
        let mut saved = self.tokens.empty(&self.device.client);
        self.tokens.replace(&mut saved, &new, self.clock.now());
        let failed = LoginError::Provider;
        let auth = self.tokens.headers(&saved);
        let auth = auth.ok_or(failed(ModelError::SignInNeeded))?;
        let who = WireRequest {
            url: self.account.clone(),
            headers: headers(),
            body: None,
            starts_slowly: false,
        };
        let user = self.transport.fetch(who, &auth).await;
        let user = user.map_err(|failure| failed(failure.as_model_error()))?;
        let account = text_in(&user["login"]).ok_or(failed(ModelError::SignInNeeded))?;
        saved["account"] = json!(account);
        let secret = Secret::new(saved.to_string());
        let stored = self.credentials.replace(credential, secret).await;
        stored.map_err(LoginError::NotSaved)?;
        Ok(account.into())
    }

    async fn account(
        &self,
        credential: &CredentialName,
    ) -> Result<Option<String>, CredentialError> {
        let saved = match self.credentials.get(credential).await {
            Ok(saved) => saved,
            Err(CredentialError::Missing(_) | CredentialError::SignInNeeded(_)) => return Ok(None),
            Err(problem) => return Err(problem),
        };
        let saved = serde_json::from_str(saved.reveal()).unwrap_or_default();
        let ours = self.tokens.ours(&saved);
        Ok(ours.and_then(|saved| text_in(&saved["account"]).map(str::to_owned)))
    }
}
