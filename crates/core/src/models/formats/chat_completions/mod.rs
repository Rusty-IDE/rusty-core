//! The Chat Completions format. OpenAI made it, and most other providers copied it. Copilot speaks it for the models that
//! know neither of the other two, such as Gemini.
//!
//! It has no hidden thinking of its own, so each provider added fields. Without them in the next request, some models
//! refuse the results of their tools:
//! - Copilot: `reasoning_text` and `reasoning_opaque`;
//! - OpenRouter: `reasoning_details`;
//! - DeepSeek, GLM and others: `reasoning_content`, which is not hidden at all.

mod reply;
mod request;

pub use reply::ChatDecoder;
pub use request::body;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The field of the models that want their shown thinking back.
pub const OPEN_THINKING: &str = "reasoning_content";

/// The thinking of one reply.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct HiddenThought {
    text: String,
    opaque: String,
    details: Vec<Value>,
    /// The text came as [`OPEN_THINKING`].
    is_open: bool,
}

impl HiddenThought {
    /// Whether a model may ask for it again.
    fn is_needed(&self) -> bool {
        self.is_open || !self.opaque.is_empty() || !self.details.is_empty()
    }

    /// A detail arrives in pieces, which have to go back as one.
    fn add_detail(&mut self, piece: &Value) {
        let last = self.details.last_mut();
        let same =
            |last: &&mut Value| last["index"] == piece["index"] && last["type"] == piece["type"];
        let (Some(last), Some(fields)) = (last.filter(same), piece.as_object()) else {
            self.details.push(piece.clone());
            return;
        };
        for (name, more) in fields.iter().filter(|(_, more)| !more.is_null()) {
            let grows = ["text", "summary", "data"].contains(&name.as_str());
            last[name] = match (last[name].as_str(), more.as_str()) {
                (Some(start), Some(more)) if grows => format!("{start}{more}").into(),
                _ => more.clone(),
            };
        }
    }
}
