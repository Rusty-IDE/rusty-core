//! The Messages format of Anthropic. Copilot speaks it for Claude, and later Anthropic itself.
//!
//! Claude's hidden thinking is saved with the reply and goes back with the next request, always as the first part of the
//! reply. Newer models refuse it when anything before it changed; see [`Conversation`](super::said::Conversation).

mod reply;
mod request;

pub use reply::MessagesDecoder;
pub use request::{body, ClaudeThinking};
