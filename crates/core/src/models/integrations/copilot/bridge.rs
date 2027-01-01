//! What Copilot does differently from the three formats.

use serde_json::{json, Value};

use super::{data_format::path, model_headers};
use crate::{
    models::{
        formats::{adjust, error, said::sends_pictures, DataFormat},
        Adjustments, Bridge, ReplyDecoder, WireFailure, WireRequest,
    },
    protocol::{Detail, IntegrationName, ModelError, ModelInfo, ModelInput},
};

/// One of the formats, at the address of Copilot.
pub struct CopilotBridge {
    pub integration: IntegrationName,
    pub address: String,
    pub format: DataFormat,
}

/// In this format, Copilot reads Claude's cache only up to a mark of its own. It is after the instructions, and after the
/// latest message. Other models cache without one.
fn marked_for_cache(mut body: Value) -> Value {
    let is_claude = body["model"]
        .as_str()
        .is_some_and(|name| name.starts_with("claude"));
    if let (true, Some(messages)) = (is_claude, body["messages"].as_array_mut()) {
        for place in [0, messages.len().saturating_sub(1)] {
            messages[place]["copilot_cache_control"] = json!({ "type": "ephemeral" });
        }
    }
    body
}

/// In this format, Copilot gets the instructions as the first message, which is how the old core sends them.
fn with_first_message(mut body: Value) -> Value {
    let instructions = body["instructions"].take();
    if let Some(items) = body["input"].as_array_mut() {
        let text = json!([{ "type": "input_text", "text": instructions }]);
        items.insert(0, json!({ "role": "system", "content": text }));
    }
    if let Some(body) = body.as_object_mut() {
        body.remove("instructions");
    }
    body
}

/// What went wrong. GitHub's own words for an account without Copilot do not say what to do.
pub fn explained(failure: &WireFailure) -> ModelError {
    match failure {
        WireFailure::Status { body, .. } if body.contains("not authorized to use this Copilot") => {
            ModelError::BadRequest(Detail {
                text: "this GitHub account has no active Copilot subscription, or its company does not allow this app"
                    .into(),
            })
        }
        WireFailure::Status { .. }
        | WireFailure::Connection(_)
        | WireFailure::TimedOut
        | WireFailure::Cancelled => error(failure),
    }
}

impl Bridge for CopilotBridge {
    fn request(
        &self,
        input: &ModelInput,
        info: &ModelInfo,
        adjustments: &Adjustments,
    ) -> Result<WireRequest, ModelError> {
        let mut headers = model_headers(input.asked_by);
        if sends_pictures(input, info, adjustments) {
            // Without it, Copilot refuses pictures.
            headers.push(("copilot-vision-request".into(), "true".into()));
        }
        let body = self
            .format
            .body(input, info, adjustments, &self.integration)?;
        let body = match self.format {
            DataFormat::Messages(_) => {
                headers.push(("anthropic-version".into(), "2023-06-01".into()));
                body
            }
            DataFormat::Responses => with_first_message(body),
            DataFormat::ChatCompletions => marked_for_cache(body),
        };
        Ok(WireRequest {
            url: format!("{}{}", self.address, path(self.format)),
            headers,
            body: Some(body),
            starts_slowly: false,
        })
    }

    fn adjust(&self, failure: &WireFailure, adjustments: &Adjustments) -> Option<Adjustments> {
        adjust(failure, adjustments)
    }

    fn decoder(&self, info: &ModelInfo) -> Box<dyn ReplyDecoder> {
        self.format.decoder(&self.integration, info)
    }

    fn error(&self, failure: &WireFailure) -> ModelError {
        explained(failure)
    }
}
