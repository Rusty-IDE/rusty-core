//! Asking a service that needs a key.

use std::sync::Arc;

use serde_json::Value;

use super::SearchProblem;
use crate::{
    models::{AuthHeaders, Transport, WireRequest},
    protocol::{CredentialError, CredentialName, Credentials, RunScope, Secret},
};

/// The way to a service, and where its key is.
pub struct WithKey {
    /// Sends the request.
    pub network: Arc<dyn Transport>,
    /// Has the key.
    pub credentials: Arc<dyn Credentials>,
    /// The key's name.
    pub key: CredentialName,
}

impl WithKey {
    /// Sends a request and gives the whole answer.
    pub(super) async fn ask(
        &self,
        url: &str,
        body: Value,
        scope: &RunScope,
    ) -> Result<Value, SearchProblem> {
        let key = self.credentials.get(&self.key).await;
        let key = key.map_err(|error| match error {
            CredentialError::Missing(_) | CredentialError::SignInNeeded(_) => SearchProblem::NoKey,
            CredentialError::Unavailable(why) => {
                SearchProblem::Failed(format!("has a key that cannot be read: {why}"))
            }
        })?;
        let request = WireRequest {
            url: url.into(),
            headers: Vec::new(),
            body: Some(body),
            starts_slowly: false,
        };
        let sign = Secret::new(format!("Bearer {}", key.reveal()));
        let auth = AuthHeaders {
            headers: vec![("authorization".into(), sign)],
        };
        tokio::select! {
            answer = self.network.fetch(request, &auth) => Ok(answer?),
            () = scope.cancel.cancelled() => Err(SearchProblem::Cancelled),
        }
    }
}

/// Reads the list of results out of an answer.
pub(super) fn results<R: serde::de::DeserializeOwned>(
    mut answer: Value,
) -> Result<Vec<R>, SearchProblem> {
    let results = serde_json::from_value(answer["results"].take());
    results.map_err(|error| SearchProblem::Failed(format!("gave an unknown answer: {error}")))
}
