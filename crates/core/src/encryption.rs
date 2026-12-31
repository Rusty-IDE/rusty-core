//! How all connections of the core are encrypted, so that only one library for it is built in.

use rustls::crypto::CryptoProvider;

/// `ring` is marked as old in `rustls` 0.23.48, because it has no protection against quantum computers. The connections are as
/// safe as before. The other choice, `aws-lc-rs`, needs a C compiler and more on Windows, so we wait until servers ask for it.
#[allow(deprecated, reason = "see above")]
pub(crate) fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}
