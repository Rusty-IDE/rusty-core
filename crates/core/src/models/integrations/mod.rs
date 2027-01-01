//! One folder per provider. The providers with a key share one, `with_key`.
//!
//! Each holds its [`Integration`](super::Integration) and its own [`Bridge`](super::Bridge) for each data
//! format it uses.

mod codex;
mod copilot;
mod with_key;

pub use codex::Codex;
pub use copilot::{Copilot, OldCopilotSignIn, RenewedSignIn, COPILOT_KEYCHAIN};
pub use with_key::{KeyProvider, OwnServer, QwenRegion, ServerFormat};
