//! Mistral. It speaks Chat Completions, but refuses what it does not know.
//!
//! Known weakness: its list does not tell the longest reply, nor which efforts a model knows. Every model that thinks knows
//! "high", so only that one is offered.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::Value;

use super::service::{listed, Service};
use crate::protocol::{Effort, ModelInfo, ModelInput};

/// Mistral accepts only ids of this length, made of letters and numbers.
const ID_LENGTH: usize = 9;

pub struct Mistral;

impl Service for Mistral {
    fn address(&self) -> &str {
        "https://api.mistral.ai/v1"
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        let can = &entry["capabilities"];
        if can["completion_chat"] == false {
            return None;
        }
        let window = &entry["max_context_length"];
        let mut info = listed(entry, &entry["name"], window, &Value::Null);
        info.can.use_tools = can["function_calling"] != false;
        info.can.see_pictures = can["vision"] == true;
        if can["reasoning"] == true {
            info.can.think = true;
            info.efforts = vec![Effort::High];
        }
        Some(info)
    }

    fn adapt(&self, body: &mut Value, input: &ModelInput) {
        if let Some(body) = body.as_object_mut() {
            // It tells the usage without being asked.
            body.remove("stream_options");
            body.insert(
                "prompt_cache_key".into(),
                input.cache_key.0.to_string().into(),
            );
        }
        for message in body["messages"].as_array_mut().into_iter().flatten() {
            accept_id(message.get_mut("tool_call_id"));
            let calls = message.get_mut("tool_calls").and_then(Value::as_array_mut);
            for call in calls.into_iter().flatten() {
                accept_id(call.get_mut("id"));
            }
        }
    }
}

/// Replaces an id of another provider, when the user changed the model. The same id always becomes the same new one.
fn accept_id(id: Option<&mut Value>) {
    let Some(id) = id else { return };
    let old = id.as_str().unwrap_or_default();
    if old.len() == ID_LENGTH && old.chars().all(|letter| letter.is_ascii_alphanumeric()) {
        return;
    }
    let mut hash = DefaultHasher::new();
    old.hash(&mut hash);
    let mut new = format!("{:016x}", hash.finish());
    new.truncate(ID_LENGTH);
    *id = new.into();
}
