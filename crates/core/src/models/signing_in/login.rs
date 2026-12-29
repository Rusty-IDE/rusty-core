//! The first sign-in, with the user in front of a browser.

use async_trait::async_trait;

use crate::protocol::{CredentialError, CredentialName, ModelError};

/// Lets the user sign in to a provider, without a plain key. After it, a [`SignIn`](super::SignIn) uses the credential and
/// renews it.
///
/// Every implementation must:
/// - send the user only to an address of the provider;
/// - save the credential only after the provider said whose it is;
/// - end by itself when the user does nothing;
/// - leave nothing behind when it is dropped. That is how an app cancels it.
///
/// Implementations: Copilot. Codex still signs in with its own program.
///
/// Known weakness: a renewal of the old credential that runs at the same moment can save over the new one. The user then
/// has to sign in again.
#[async_trait]
pub trait Login: Send + Sync {
    /// Signs in, saves the credential under this name and gives the name of the account. `show` is called once, with what
    /// the user has to do.
    async fn sign_in(
        &self,
        credential: &CredentialName,
        show: &(dyn Fn(LoginStep) + Send + Sync),
    ) -> Result<String, LoginError>;

    /// The name of the account whose credential is saved under this name. `None` when nobody is signed in there. It does not
    /// ask the provider, so the credential may no longer work.
    async fn account(&self, credential: &CredentialName)
        -> Result<Option<String>, CredentialError>;
}

/// What the user has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginStep {
    /// The page to open.
    pub address: String,
    /// The code to type there.
    pub code: String,
}

/// Why nobody is signed in now. A credential from before is still there.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoginError {
    /// The user said no.
    #[error("the sign-in was declined")]
    Declined,
    /// The code is no longer valid.
    #[error("the sign-in took too long; start it again")]
    Expired,
    /// The provider did not do its part.
    #[error("the provider did not sign in: {0}")]
    Provider(ModelError),
    /// The credential could not be saved.
    #[error("the sign-in could not be saved: {0}")]
    NotSaved(CredentialError),
}
