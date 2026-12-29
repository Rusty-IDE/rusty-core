//! Login with a code that the user types on a page of the provider.
//!
//! This is a standard, the "device authorization grant" of OAuth. The app needs no secret and no address of its own.

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::time::{sleep, timeout};

use super::{text_in, LoginError, LoginStep};
use crate::{
    models::{Transport, WireFailure},
    protocol::{Detail, ModelError, Secret},
};

/// Added to each wait. Clocks differ a little, and a provider slows down who asks too early.
const MARGIN: Duration = Duration::from_secs(3);

/// The longest a provider can make us wait, whatever it says.
const LONGEST: u64 = 60 * 60;

/// How a provider does it.
///
/// Known weakness: the standard lets a provider say "not yet" with an error status, and [`Transport::exchange`] hides
/// what such an answer says. GitHub uses a normal status. One that does not needs a change here.
pub struct DeviceLogin {
    /// Gives a code.
    pub codes: String,
    /// Gives the tokens, once the user typed the code.
    pub tokens: String,
    /// The pages of the provider begin with this.
    pub pages: String,
    /// The public name of our app at the provider.
    pub client: String,
    /// What the app may do.
    pub scope: String,
}

#[derive(Deserialize)]
struct Code {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "usual_interval")]
    interval: u64,
    expires_in: u64,
}

/// What the standard says when the provider does not.
fn usual_interval() -> u64 {
    5
}

impl DeviceLogin {
    /// Shows the code, waits until the user typed it, and gives the tokens as the provider sent them.
    pub async fn tokens(
        &self,
        transport: &dyn Transport,
        show: &(dyn Fn(LoginStep) + Send + Sync),
    ) -> Result<Value, LoginError> {
        let form = [("client_id", &*self.client), ("scope", &*self.scope)];
        let answer = ask(transport, &self.codes, &form).await;
        let answer = answer.map_err(|failure| LoginError::Provider(failure.as_model_error()))?;
        let code = Code::deserialize(answer).map_err(|_| unexpected())?;
        if !code.verification_uri.starts_with(&self.pages) {
            return Err(unexpected());
        }
        show(LoginStep {
            address: code.verification_uri.clone(),
            code: code.user_code.clone(),
        });
        let valid = Duration::from_secs(code.expires_in.min(LONGEST));
        let tokens = timeout(valid, self.wait(transport, &code)).await;
        tokens.unwrap_or(Err(LoginError::Expired))
    }

    async fn wait(&self, transport: &dyn Transport, code: &Code) -> Result<Value, LoginError> {
        let form = [
            ("client_id", &*self.client),
            ("device_code", &*code.device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ];
        let mut interval = code.interval;
        loop {
            sleep(Duration::from_secs(interval.min(LONGEST)) + MARGIN).await;
            let answer = match ask(transport, &self.tokens, &form).await {
                Ok(answer) => answer,
                // The user may be typing. A short break of the network must not end it.
                Err(failure) if may_work_later(&failure) => continue,
                Err(failure) => return Err(LoginError::Provider(failure.as_model_error())),
            };
            if text_in(&answer["access_token"]).is_some() {
                return Ok(answer);
            }
            match answer["error"].as_str() {
                Some("authorization_pending") => {}
                Some("slow_down") => {
                    let longer = answer["interval"].as_u64().unwrap_or_default();
                    interval = longer.max(interval + 5);
                }
                Some("access_denied") => return Err(LoginError::Declined),
                Some("expired_token") => return Err(LoginError::Expired),
                _ => return Err(unexpected()),
            }
        }
    }
}

fn may_work_later(failure: &WireFailure) -> bool {
    let problem = failure.as_model_error();
    matches!(
        problem,
        ModelError::Temporary(_) | ModelError::RateLimited { .. }
    )
}

async fn ask(
    transport: &dyn Transport,
    url: &str,
    form: &[(&str, &str)],
) -> Result<Value, WireFailure> {
    let secret = |(name, value): &(&str, &str)| ((*name).into(), Secret::new((*value).into()));
    let answer = transport
        .exchange(url, form.iter().map(secret).collect())
        .await?;
    // An answer without any form is refused by whoever reads it.
    Ok(serde_json::from_str(answer.reveal()).unwrap_or_default())
}

/// Does not repeat the answer, because it may hold a secret.
fn unexpected() -> LoginError {
    LoginError::Provider(ModelError::BadReply(Detail {
        text: "the answer to the sign-in has an unknown form".into(),
    }))
}
