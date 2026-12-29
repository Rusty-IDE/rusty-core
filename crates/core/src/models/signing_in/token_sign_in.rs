//! Sign-in with tokens that end and are renewed.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use serde_json::Value;
use tokio::sync::Mutex;

use super::sign_in::no_credential;
use crate::{
    models::{AuthHeaders, SignIn, Transport, WireFailure},
    protocol::{Clock, CredentialName, Credentials, ModelError, Secret, Timestamp},
};

/// How long before its end a token is renewed, so that it does not end during a call.
const RENEW_BEFORE: Duration = Duration::from_secs(5 * 60);

/// What differs between the tokens of two providers: where they are in the saved text. Does no I/O.
///
/// Implementations: one for each provider with such a sign-in.
pub trait TokenKind: Send + Sync {
    /// When the token ends. A token that does not say so is used until it is refused.
    fn end(&self, saved: &Value) -> Option<Timestamp>;

    /// What to send for a new one. `None` when only the user can get one.
    fn renewal(&self, saved: &Value) -> Option<Renewal>;

    /// Puts new tokens in place of the old ones.
    fn replace(&self, saved: &mut Value, new: &Value, now: Timestamp);

    /// The headers. `None` when something is missing.
    fn headers(&self, saved: &Value) -> Option<AuthHeaders>;
}

/// What a provider needs to give a new token.
pub struct Renewal {
    /// Where to ask.
    pub url: String,
    /// The public name of the program that the user signed in with.
    pub client: String,
    /// The token that allows it. It usually works only once.
    pub token: Secret,
}

/// Reads tokens from the store of credentials, and renews them.
pub struct TokenSignIn {
    kind: Box<dyn TokenKind>,
    credentials: Arc<dyn Credentials>,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    /// Held while signing, so that runs at the same time renew only once. A renewal makes the old token useless.
    turn: Mutex<()>,
}

impl TokenSignIn {
    /// Signs with tokens of this kind.
    pub fn new(
        kind: Box<dyn TokenKind>,
        credentials: Arc<dyn Credentials>,
        transport: Arc<dyn Transport>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            kind,
            credentials,
            transport,
            clock,
            turn: Mutex::default(),
        }
    }

    async fn saved(&self, credential: &CredentialName) -> Result<Value, ModelError> {
        let secret = self.credentials.get(credential).await;
        as_json(&secret.map_err(|error| no_credential(&error))?)
    }

    /// New tokens are saved before anyone uses them.
    async fn sign(
        &self,
        credential: &CredentialName,
        mut saved: Value,
    ) -> Result<AuthHeaders, ModelError> {
        let signed = self.kind.headers(&saved);
        if let Some(headers) = signed.clone() {
            if !self.ends_within(&saved, RENEW_BEFORE) {
                return Ok(headers);
            }
        }
        let new = match (self.new_tokens(&saved).await, signed) {
            (Ok(new), _) => new,
            // The old one still works for a moment.
            (Err(_), Some(headers)) if !self.ends_within(&saved, Duration::ZERO) => {
                return Ok(headers);
            }
            (Err(error), _) => return Err(error),
        };
        self.kind.replace(&mut saved, &new, self.clock.now());
        let secret = Secret::new(saved.to_string());
        let replaced = self.credentials.replace(credential, secret).await;
        replaced.map_err(|error| no_credential(&error))?;
        self.kind.headers(&saved).ok_or(ModelError::SignInNeeded)
    }

    async fn new_tokens(&self, saved: &Value) -> Result<Value, ModelError> {
        let renewal = self.kind.renewal(saved).ok_or(ModelError::SignInNeeded)?;
        let form = vec![
            ("grant_type".into(), Secret::new("refresh_token".into())),
            ("refresh_token".into(), renewal.token),
            ("client_id".into(), Secret::new(renewal.client)),
        ];
        let answer = self.transport.exchange(&renewal.url, form).await;
        let new = as_json(&answer.map_err(|failure| not_renewed(&failure))?)?;
        // GitHub refuses without an error status.
        text_in(&new["access_token"]).ok_or(ModelError::SignInNeeded)?;
        Ok(new)
    }

    /// Whether the token ends within this time.
    fn ends_within(&self, saved: &Value, time: Duration) -> bool {
        let end = self.kind.end(saved);
        end.is_some_and(|end| end <= self.clock.now() + time)
    }
}

#[async_trait]
impl SignIn for TokenSignIn {
    /// Another program can use the same sign-in, such as Codex. When it renews first, our renewal is refused, and what it
    /// saved is used.
    async fn headers(&self, credential: &CredentialName) -> Result<AuthHeaders, ModelError> {
        let _turn = self.turn.lock().await;
        let saved = self.saved(credential).await?;
        let refused = match self.sign(credential, saved.clone()).await {
            Err(ModelError::SignInNeeded) => ModelError::SignInNeeded,
            done => return done,
        };
        let now = self.saved(credential).await?;
        if now == saved {
            return Err(refused);
        }
        self.sign(credential, now).await
    }
}

/// A text that is there and not empty.
pub fn text_in(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}

/// Says nothing about the text, because it is secret.
fn as_json(secret: &Secret) -> Result<Value, ModelError> {
    serde_json::from_str(secret.reveal()).map_err(|_| ModelError::SignInNeeded)
}

/// A refused renewal needs the user. Anything else may work later.
fn not_renewed(failure: &WireFailure) -> ModelError {
    let refused = |status| (400..500).contains(&status) && status != 429;
    if matches!(failure, WireFailure::Status { status, .. } if refused(*status)) {
        return ModelError::SignInNeeded;
    }
    failure.as_model_error()
}
