//! The Responses format of OpenAI. Codex speaks it, and later OpenAI itself and some models of Copilot.
//!
//! The provider keeps nothing: each request holds the whole conversation. The model's hidden thinking comes to us
//! encrypted, is saved with the reply, and goes back with the next request.

mod reply;
mod request;

pub use reply::ResponsesDecoder;
pub use request::body;

use serde::{Deserialize, Serialize};

/// One piece of hidden thinking.
#[derive(Debug, Serialize, Deserialize)]
struct HiddenThought {
    /// How many tool calls of the reply came before it.
    after_calls: usize,
    encrypted: String,
}
