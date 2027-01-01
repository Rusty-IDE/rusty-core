//! OpenRouter. It passes requests on to many other providers, always in the Chat Completions format.

use serde_json::{json, Value};

use super::service::{efforts, has, listed, Service, USUAL_EFFORTS};
use crate::protocol::{ModelInfo, ModelInput};

pub struct OpenRouter;

impl Service for OpenRouter {
    fn address(&self) -> &str {
        "https://openrouter.ai/api/v1"
    }

    fn tells_cost(&self) -> bool {
        true
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        // These answer only within a day.
        let is_batch = entry["id"]
            .as_str()
            .is_some_and(|id| id.ends_with(":batch"));
        let output = &entry["architecture"]["output_modalities"];
        if is_batch || (output.is_array() && !has(output, "text")) {
            return None;
        }
        let longest = &entry["top_provider"]["max_completion_tokens"];
        let mut info = listed(entry, &entry["name"], &entry["context_length"], longest);
        info.can.see_pictures = has(&entry["architecture"]["input_modalities"], "image");
        let known = &entry["supported_parameters"];
        if known.is_array() {
            info.can.use_tools = has(known, "tools");
            info.can.answer_in_json = has(known, "structured_outputs");
            info.can.think = has(known, "reasoning");
        }
        if info.can.think {
            info.efforts = efforts(&entry["reasoning"]["supported_efforts"]);
            if info.efforts.is_empty() {
                info.efforts = USUAL_EFFORTS.into();
            }
        }
        Some(info)
    }

    /// OpenRouter shows these names to the user in its list of requests.
    fn headers(&self, _input: &ModelInput) -> Vec<(String, String)> {
        vec![
            ("http-referer".into(), "https://rusty.dev".into()),
            ("x-title".into(), "Rusty".into()),
        ]
    }

    fn adapt(&self, body: &mut Value, input: &ModelInput) {
        // All requests with the same id go to the same provider, whose cache then works.
        body["session_id"] = input.cache_key.0.to_string().into();
        if let Some(effort) = body
            .as_object_mut()
            .and_then(|body| body.remove("reasoning_effort"))
        {
            body["reasoning"] = json!({ "effort": effort });
        }
        mark_for_cache(body);
    }
}

/// Claude and Gemini read their cache only up to a mark. One is after the instructions, and one after the latest message.
fn mark_for_cache(body: &mut Value) {
    let model = body["model"].as_str().unwrap_or_default();
    let model = model.trim_start_matches('~');
    let wants_marks = model.starts_with("anthropic/") || model.starts_with("google/");
    let Some(messages) = body["messages"].as_array_mut().filter(|_| wants_marks) else {
        return;
    };
    let has_text = |message: &Value| {
        message["content"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    };
    let last = messages.iter().rposition(has_text).unwrap_or_default();
    for place in [0, last] {
        // The same message twice is already marked.
        if let Some(text) = messages[place]["content"].as_str() {
            let mark = json!({ "type": "ephemeral" });
            messages[place]["content"] =
                json!([{ "type": "text", "text": text, "cache_control": mark }]);
        }
    }
}
