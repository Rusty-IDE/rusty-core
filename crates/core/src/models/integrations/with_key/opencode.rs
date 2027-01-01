//! OpenCode Zen and OpenCode Go. Both offer models of many companies, each in the format of its company.

use serde_json::Value;

use super::service::{efforts, has, listed, Service};
use crate::{
    models::formats::{messages::ClaudeThinking, DataFormat},
    protocol::{ModelInfo, ModelInput},
};

/// The two offers of OpenCode. Each has its own address and models.
pub enum OpenCode {
    /// Paid by use.
    Zen,
    /// A subscription.
    Go,
}

impl Service for OpenCode {
    fn address(&self) -> &str {
        match self {
            Self::Zen => "https://opencode.ai/zen/v1",
            Self::Go => "https://opencode.ai/zen/go/v1",
        }
    }

    /// The list says everything, also which format a model speaks. Gemini speaks only Google's own, so it is left out.
    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        if entry["type"].as_str().is_some_and(|kind| kind != "chat") {
            return None;
        }
        let (can, limit) = (&entry["capabilities"], &entry["limit"]);
        let mut info = listed(entry, &entry["name"], &limit["context"], &limit["output"]);
        let format = match entry["api"].as_object() {
            Some(accepted) => {
                let recommended = entry["recommended_api"].as_str().into_iter();
                let mut names = recommended.chain(accepted.keys().map(String::as_str));
                names.find_map(format_named)?
            }
            None => format_by_name(&info.name.0),
        };
        info.can.see_pictures = sees_pictures(&entry["modalities"]["input"]);
        info.can.use_tools = can["tools"]["supported"] != false;
        info.efforts = efforts(&can["reasoning"]["effort"]);
        let only_budget = info.efforts.is_empty() && can["reasoning"]["budget"].is_object();
        info.can.think = !info.efforts.is_empty() || only_budget;
        let format = if only_budget && matches!(format, DataFormat::Messages(_)) {
            DataFormat::Messages(ClaudeThinking::Budget)
        } else {
            format
        };
        info.route = Some(format.name().into());
        Some(info)
    }

    /// Go refuses requests without it. With it, all requests of a conversation find the same cache.
    fn headers(&self, input: &ModelInput) -> Vec<(String, String)> {
        vec![("x-opencode-session".into(), input.cache_key.0.to_string())]
    }
}

fn sees_pictures(inputs: &Value) -> bool {
    has(inputs, "image")
        || inputs.as_array().is_some_and(|inputs| {
            inputs.iter().any(|input| {
                input
                    .as_str()
                    .is_some_and(|kind| kind.starts_with("image/"))
            })
        })
}

/// The format with OpenCode's name for it.
fn format_named(name: &str) -> Option<DataFormat> {
    match name {
        "messages" => Some(DataFormat::Messages(ClaudeThinking::Adaptive)),
        "responses" => Some(DataFormat::Responses),
        "chat-completions" => Some(DataFormat::ChatCompletions),
        _ => None,
    }
}

/// For a model that is not on the list.
fn format_by_name(name: &str) -> DataFormat {
    if name.starts_with("claude-") {
        DataFormat::Messages(ClaudeThinking::Adaptive)
    } else if name.starts_with("gpt-") || name.starts_with("grok-") {
        DataFormat::Responses
    } else {
        DataFormat::ChatCompletions
    }
}
