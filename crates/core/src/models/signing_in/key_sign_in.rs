//! Sign-in with a plain key.

use std::sync::Arc;

use async_trait::async_trait;

use super::sign_in::no_credential;
use crate::models::{AuthHeaders, SignIn};
use crate::protocol::{CredentialName, Credentials, ModelError, Secret};

/// Puts a key that never ends into one header, and adds the other headers a server wants.
pub struct KeySignIn {
    credentials: Arc<dyn Credentials>,
    place: KeyPlace,
    more: Vec<(String, CredentialName)>,
}

impl KeySignIn {
    /// Reads keys from `credentials` and puts them in `place`.
    pub fn new(credentials: Arc<dyn Credentials>, place: KeyPlace) -> Self {
        Self {
            credentials,
            place,
            more: Vec::new(),
        }
    }

    /// Also sends these headers. Each has the name of the credential with its value.
    pub fn with_headers(mut self, headers: &[(String, CredentialName)]) -> Self {
        self.more = headers.into();
        self
    }

    /// The header with the key, unless none is wanted.
    async fn key(
        &self,
        credential: &CredentialName,
    ) -> Result<Option<(String, Secret)>, ModelError> {
        if self.place == KeyPlace::Nowhere {
            return Ok(None);
        }
        let key = self.credentials.get(credential).await;
        let key = key.map_err(|error| no_credential(&error))?;
        // A copied key often has a line end.
        let key = key.reveal().trim();
        if key.is_empty() {
            return Err(ModelError::SignInNeeded);
        }
        Ok(Some(match &self.place {
            KeyPlace::Header(name) => (name.clone(), Secret::new(key.into())),
            KeyPlace::Bearer | KeyPlace::Nowhere => {
                let value = Secret::new(format!("Bearer {key}"));
                ("authorization".into(), value)
            }
        }))
    }
}

#[async_trait]
impl SignIn for KeySignIn {
    async fn headers(&self, credential: &CredentialName) -> Result<AuthHeaders, ModelError> {
        let mut headers = Vec::from_iter(self.key(credential).await?);
        for (name, credential) in &self.more {
            let value = self.credentials.get(credential).await;
            let value = value.map_err(|error| no_credential(&error))?;
            headers.push((name.clone(), value));
        }
        Ok(AuthHeaders { headers })
    }
}

/// Where a provider expects the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyPlace {
    /// `Authorization: Bearer <key>`.
    Bearer,
    /// Nowhere. For a server of the user that needs none.
    Nowhere,
    /// A header with this name, such as `x-api-key`.
    Header(String),
}
