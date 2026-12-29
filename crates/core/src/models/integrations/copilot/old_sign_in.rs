//! A sign-in as the old core saves it. Both cores use the same one, so nobody has to sign in twice, and a renewal by one of
//! them also works for the other.
//!
//! When the old core is gone, this file can go too.

use serde_json::{json, Value};

use crate::{models::text_in, protocol::Secret};

/// The name of the old core's entries in the Keychain.
pub const COPILOT_KEYCHAIN: &str = "rusty-copilot-inference";

/// The file `copilot-inference-auth.json`. On a Mac it holds no token, because they are in the Keychain.
pub struct OldCopilotSignIn(Value);

impl OldCopilotSignIn {
    /// `None` when the text is not such a file.
    pub fn read(file: &str) -> Option<Self> {
        let file: Value = serde_json::from_str(file).ok()?;
        for part in ["host", "login", "oauth_client_id"] {
            text_in(&file[part])?;
        }
        Some(Self(file))
    }

    /// Where the user signed in.
    pub fn host(&self) -> &str {
        self.0["host"].as_str().unwrap_or_default()
    }

    /// The account of the entry in the Keychain. `None` when the tokens are in the file.
    pub fn keychain_account(&self) -> Option<String> {
        let login = self.0["login"].as_str()?;
        (self.0["keychain"] == true).then(|| format!("https://{}:{login}", self.host()))
    }

    /// The credential for [`Copilot`](super::Copilot). `keychain` is what the entry there holds. `None` when a token is
    /// missing, so the user has to sign in.
    pub fn credential(&self, keychain: Option<&Secret>) -> Option<Secret> {
        let file = &self.0;
        let tokens = match keychain {
            // The first versions kept only the token itself there.
            Some(secret) => serde_json::from_str(secret.reveal())
                .unwrap_or_else(|_| json!({ "access_token": secret.reveal() })),
            None => {
                json!({ "access_token": file["oauth_token"], "refresh_token": file["oauth_refresh_token"] })
            }
        };
        text_in(&tokens["access_token"])?;
        let credential = json!({
            "host": file["host"],
            "account": file["login"],
            "client_id": file["oauth_client_id"],
            "access_token": tokens["access_token"],
            "refresh_token": tokens["refresh_token"],
            "expires_at": file["expires_at"],
        });
        Some(Secret::new(credential.to_string()))
    }

    /// Takes in a renewed credential. `None` when it belongs to another account, because the user signed in again while it
    /// was renewed.
    pub fn renewed(mut self, credential: &Secret) -> Option<RenewedSignIn> {
        let new: Value = serde_json::from_str(credential.reveal()).ok()?;
        let file = &mut self.0;
        if (&new["host"], &new["account"]) != (&file["host"], &file["login"]) {
            return None;
        }
        file["expires_at"] = new["expires_at"].clone();
        // It was about the token that is used up now.
        file["refresh_expires_at"] = Value::Null;
        let (access, refresh) = (&new["access_token"], &new["refresh_token"]);
        let keychain = (file["keychain"] == true).then(|| {
            let tokens = json!({ "access_token": access, "refresh_token": refresh });
            Secret::new(tokens.to_string())
        });
        if keychain.is_none() {
            file["oauth_token"] = access.clone();
            file["oauth_refresh_token"] = refresh.clone();
        }
        let file = Secret::new(self.0.to_string());
        Some(RenewedSignIn { file, keychain })
    }
}

/// What to save after a renewal. First the entry in the Keychain, so that a crash between the two loses no token.
pub struct RenewedSignIn {
    /// The new text of the file.
    pub file: Secret,
    /// The new entry, when the tokens are there.
    pub keychain: Option<Secret>,
}
