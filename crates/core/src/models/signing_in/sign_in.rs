//! Signs requests to a provider.

use async_trait::async_trait;

use crate::protocol::{CredentialError, CredentialName, Detail, ModelError, Secret};

/// Turns a stored credential into the headers a provider wants, and renews it when needed.
///
/// Every implementation must:
/// - renew a credential shortly before it ends, so it does not end during a call;
/// - renew the same credential only once at a time, also when several runs need it, because the old one may stop
///   working at once;
/// - save a renewed credential before using it;
/// - return `ModelError::SignInNeeded` when only the user can fix it;
/// - limit how long it waits.
///
/// Implementations: `KeySignIn` for providers with a plain key, and `TokenSignIn` for Codex and Copilot.
///
/// Known weakness: a program outside this one, such as the Codex command line, may renew the same credential at
/// the same moment. One of the two then has to sign in again.
#[async_trait]
pub trait SignIn: Send + Sync {
    /// The headers for one request.
    async fn headers(&self, credential: &CredentialName) -> Result<AuthHeaders, ModelError>;
}

/// The headers that prove who is asking. They cannot be printed, because each value is a [`Secret`].
#[derive(Clone)]
pub struct AuthHeaders {
    /// Name and value of each.
    pub headers: Vec<(String, Secret)>,
}

/// What a credential that cannot be read means for a request.
pub(super) fn no_credential(error: &CredentialError) -> ModelError {
    match error {
        CredentialError::Missing(_) | CredentialError::SignInNeeded(_) => ModelError::SignInNeeded,
        CredentialError::Unavailable(why) => ModelError::Temporary(Detail { text: why.clone() }),
    }
}
