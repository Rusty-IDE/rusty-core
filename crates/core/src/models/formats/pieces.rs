//! Reading the pieces of an answer.

use serde_json::Value;
use uuid::Uuid;

use crate::{
    models::WireFrame,
    protocol::{CallId, Detail, ModelError, Tokens, ToolArguments, ToolCallRequest},
};

/// The JSON of a piece. `None` for the mark that some providers send after the last one.
pub fn json(frame: &WireFrame) -> Result<Option<Value>, ModelError> {
    if frame.data.trim() == "[DONE]" {
        return Ok(None);
    }
    let data = serde_json::from_str(&frame.data);
    data.map(Some).map_err(|error| bad_reply(&error))
}

/// The answer cannot be read.
pub fn bad_reply(error: &serde_json::Error) -> ModelError {
    ModelError::BadReply(Detail {
        text: format!("a piece of the reply has an unknown form: {error}"),
    })
}

/// The answer stopped without saying why.
pub fn ended_early() -> ModelError {
    ModelError::Temporary(Detail {
        text: "the reply ended early".into(),
    })
}

/// A text, or nothing.
pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

/// A number of tokens, or unknown.
pub fn tokens(value: &Value) -> Option<Tokens> {
    value.as_u64().map(Tokens)
}

/// The id a provider gave a call, or a new one.
pub fn call_id(value: &Value) -> CallId {
    let id = value.as_str().filter(|id| !id.is_empty());
    CallId(id.map_or_else(
        || format!("call_{}", Uuid::new_v4().simple()),
        str::to_owned,
    ))
}

/// A tool call whose arguments arrive in pieces.
pub struct OpenCall {
    pub call: CallId,
    pub name: String,
    pub arguments: String,
}

impl OpenCall {
    /// The complete call. Arguments that are not JSON are marked as broken, for the model to correct.
    pub fn ready(self) -> ToolCallRequest {
        let text = self.arguments;
        let json = if text.trim().is_empty() { "{}" } else { &text };
        let arguments = match serde_json::from_str(json) {
            Ok(arguments) => ToolArguments::Json(arguments),
            Err(problem) => ToolArguments::Broken {
                problem: problem.to_string(),
                text,
            },
        };
        ToolCallRequest {
            call: self.call,
            name: self.name,
            arguments,
        }
    }
}
