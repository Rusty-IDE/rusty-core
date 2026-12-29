//! The tokens of a GitHub account.

use serde_json::{json, Value};

use super::addresses::Addresses;
use crate::{
    models::{text_in, AuthHeaders, Renewal, TokenKind},
    protocol::{Secret, Timestamp},
};

/// Tokens in a JSON with:
/// - `host`: the GitHub they belong to. They are never sent to another one;
/// - `account`: the name of the user;
/// - `client_id`: the public name of the app the user signed in with;
/// - `access_token`, and when GitHub gave one that ends, `refresh_token` and `expires_at`, in seconds since 1970.
pub struct CopilotTokens {
    host: String,
    renew_at: String,
}

impl CopilotTokens {
    pub fn new(addresses: &Addresses) -> Self {
        Self {
            host: addresses.host.clone(),
            renew_at: addresses.tokens.clone(),
        }
    }

    /// The JSON before there is a token.
    pub fn empty(&self, client: &str) -> Value {
        json!({ "host": self.host, "client_id": client })
    }

    /// `None` when the tokens belong to another GitHub.
    pub fn ours<'a>(&self, saved: &'a Value) -> Option<&'a Value> {
        (saved["host"] == self.host.as_str()).then_some(saved)
    }
}

impl TokenKind for CopilotTokens {
    fn end(&self, saved: &Value) -> Option<Timestamp> {
        Timestamp::from_timestamp(saved["expires_at"].as_i64()?, 0)
    }

    fn renewal(&self, saved: &Value) -> Option<Renewal> {
        let saved = self.ours(saved)?;
        Some(Renewal {
            url: self.renew_at.clone(),
            client: text_in(&saved["client_id"])?.into(),
            token: Secret::new(text_in(&saved["refresh_token"])?.into()),
        })
    }

    fn replace(&self, saved: &mut Value, new: &Value, now: Timestamp) {
        for field in ["access_token", "refresh_token"] {
            if let Some(token) = text_in(&new[field]) {
                saved[field] = token.into();
            }
        }
        let lasts = new["expires_in"].as_i64();
        saved["expires_at"] = lasts.map(|seconds| now.timestamp() + seconds).into();
    }

    fn headers(&self, saved: &Value) -> Option<AuthHeaders> {
        let token = text_in(&self.ours(saved)?["access_token"])?;
        let value = Secret::new(format!("Bearer {token}"));
        Some(AuthHeaders {
            headers: vec![("authorization".into(), value)],
        })
    }
}
