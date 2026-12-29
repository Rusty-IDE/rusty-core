//! The tokens of a ChatGPT account.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;

use crate::{
    models::{text_in, AuthHeaders, Renewal, TokenKind},
    protocol::{Secret, Timestamp},
};

const RENEW_ADDRESS: &str = "https://auth.openai.com/oauth/token";

/// The public name of the Codex program at OpenAI's sign-in. Not a secret.
const CLIENT: &str = "app_EMoamEEZ73f0CkXaXp7hrann";

/// The text of the `auth.json` that signing in to Codex writes.
pub struct CodexTokens;

impl TokenKind for CodexTokens {
    fn end(&self, saved: &Value) -> Option<Timestamp> {
        let token = text_in(&saved["tokens"]["access_token"])?;
        Timestamp::from_timestamp(claims(token)["exp"].as_i64()?, 0)
    }

    fn renewal(&self, saved: &Value) -> Option<Renewal> {
        let token = text_in(&saved["tokens"]["refresh_token"])?;
        Some(Renewal {
            url: RENEW_ADDRESS.into(),
            client: CLIENT.into(),
            token: Secret::new(token.into()),
        })
    }

    fn replace(&self, saved: &mut Value, new: &Value, now: Timestamp) {
        for field in ["access_token", "refresh_token", "id_token"] {
            if let Some(token) = text_in(&new[field]) {
                saved["tokens"][field] = token.into();
            }
        }
        saved["last_refresh"] = now.to_rfc3339().into();
    }

    fn headers(&self, saved: &Value) -> Option<AuthHeaders> {
        headers(&saved["tokens"])
    }
}

/// `None` when something is missing that only a new sign-in brings.
fn headers(tokens: &Value) -> Option<AuthHeaders> {
    let access = text_in(&tokens["access_token"])?;
    let account = text_in(&tokens["account_id"]).map(str::to_owned);
    let account = account.or_else(|| {
        let named = [&tokens["id_token"], &tokens["access_token"]];
        let mut named = named.into_iter().filter_map(text_in);
        named.find_map(|token| claim(token, "chatgpt_account_id"))
    })?;
    let mut headers = vec![
        ("authorization".into(), format!("Bearer {access}")),
        ("chatgpt-account-id".into(), account),
    ];
    // Some companies may only use computers in one part of the world.
    let place = claim(access, "chatgpt_compute_residency");
    if let Some(place) = place.filter(|place| place != "no_constraint") {
        headers.push(("x-openai-internal-codex-residency".into(), place));
    }
    let secret = |(name, value): (String, String)| (name, Secret::new(value));
    Some(AuthHeaders {
        headers: headers.into_iter().map(secret).collect(),
    })
}

fn claim(token: &str, name: &str) -> Option<String> {
    let claims = claims(token);
    let nested = &claims["https://api.openai.com/auth"][name];
    text_in(nested)
        .or_else(|| text_in(&claims[name]))
        .map(str::to_owned)
}

/// What a token says about itself. Nothing when it cannot be read.
fn claims(token: &str) -> Value {
    let middle = token.split('.').nth(1).unwrap_or_default();
    let bytes = URL_SAFE_NO_PAD.decode(middle).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}
