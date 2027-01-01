//! DeepSeek. It is paid by use; on 2027-01-01 it offers no subscription.
//!
//! It speaks all three formats. We use Chat Completions, which its guides describe best.
//!
//! Known weakness: it cannot be given a schema, only be told to answer in JSON. So the schema is in the instructions, and
//! nothing makes sure that the answer fits.

use serde_json::{json, Value};

use super::service::{efforts, has, listed, schema_in_words, Service};
use crate::{
    models::formats::chat_completions::OPEN_THINKING,
    protocol::{Effort, ModelInfo, ModelInput},
};

/// What its models have in common, for when the list leaves it out.
const WINDOW: u64 = 1_048_576;
const LONGEST_REPLY: u64 = 393_216;
const EFFORTS: [Effort; 3] = [Effort::Low, Effort::High, Effort::Max];

pub struct DeepSeek;

impl Service for DeepSeek {
    fn address(&self) -> &str {
        "https://api.deepseek.com"
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        let output = &entry["output_modalities"];
        if output.is_array() && !has(output, "text") {
            return None;
        }
        let is_known = entry["id"]
            .as_str()
            .is_some_and(|id| id.starts_with("deepseek-"));
        let told = |name: &str, usual: u64| {
            if is_known && entry[name].is_null() {
                json!(usual)
            } else {
                entry[name].clone()
            }
        };
        let window = told("context_window", WINDOW);
        let longest = told("max_output_tokens", LONGEST_REPLY);
        let mut info = listed(entry, &entry["name"], &window, &longest);
        info.can.see_pictures = has(&entry["input_modalities"], "image");
        info.efforts = efforts(&entry["effort"]["supported_levels"]);
        if info.efforts.is_empty() && is_known {
            info.efforts = EFFORTS.into();
        }
        info.can.think = !info.efforts.is_empty();
        Some(info)
    }

    fn adapt(&self, body: &mut Value, _input: &ModelInput) {
        if schema_in_words(body) {
            body["response_format"] = json!({ "type": "json_object" });
        }
        // With tools, it refuses a conversation where the thinking of any reply is missing. It is missing after the user
        // changed the model, or stopped a reply.
        for message in body["messages"].as_array_mut().into_iter().flatten() {
            if message["role"] == "assistant" && message[OPEN_THINKING].is_null() {
                message[OPEN_THINKING] = "".into();
            }
        }
    }
}
