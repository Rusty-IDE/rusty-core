//! The models of an account.

use serde::Deserialize;
use serde_json::Value;

use super::data_format::{best, usual};
use crate::{
    models::{
        formats::{messages::ClaudeThinking, DataFormat},
        ModelList,
    },
    protocol::{Abilities, Detail, Effort, ModelError, ModelInfo, ModelName, Tokens},
};

/// Careful guesses for a model that does not tell.
const WINDOW: u64 = 128_000;
const LONGEST_REPLY: u64 = 16_000;

/// Every setting may be missing or empty. A model that says little is still offered.
#[derive(Deserialize)]
struct Listed {
    id: String,
    name: Option<String>,
    model_picker_enabled: Option<bool>,
    #[serde(default)]
    policy: Value,
    #[serde(default)]
    supported_endpoints: Value,
    is_chat_default: Option<bool>,
    is_chat_fallback: Option<bool>,
    capabilities: Option<Capabilities>,
}

#[derive(Deserialize, Default)]
struct Capabilities {
    r#type: Option<String>,
    limits: Option<Limits>,
    supports: Option<Supports>,
}

#[derive(Deserialize, Default)]
struct Limits {
    max_context_window_tokens: Option<u64>,
    max_output_tokens: Option<u64>,
}

#[derive(Deserialize, Default)]
struct Supports {
    reasoning_effort: Option<Vec<String>>,
    adaptive_thinking: Option<bool>,
    max_thinking_budget: Option<u64>,
    parallel_tool_calls: Option<bool>,
    tool_calls: Option<bool>,
    vision: Option<bool>,
}

/// Reads the list. A model we cannot read is left out, so that one new field does not hide all of them.
pub fn read(answer: &Value) -> Result<ModelList, ModelError> {
    let all = answer["data"].as_array().ok_or_else(|| {
        ModelError::BadReply(Detail {
            text: "the list of models has an unknown form".into(),
        })
    })?;
    let read = all
        .iter()
        .filter_map(|model| Listed::deserialize(model).ok());
    let allowed = read.filter(is_allowed);
    let (hidden, offered): (Vec<_>, Vec<_>) =
        allowed.partition(|model| model.model_picker_enabled == Some(false));
    // Hidden models still work, so they are better than none.
    let shown = if offered.is_empty() { hidden } else { offered };
    let suggested = shown
        .iter()
        .find(|model| model.is_chat_default == Some(true));
    let fallback = || {
        shown
            .iter()
            .find(|model| model.is_chat_fallback == Some(true))
    };
    let suggested = suggested.or_else(fallback);
    let suggested = suggested.or(shown.first());
    Ok(ModelList {
        suggested: suggested.map(|model| ModelName(model.id.clone())),
        models: shown.into_iter().map(info).collect(),
    })
}

fn is_allowed(model: &Listed) -> bool {
    let kind = model
        .capabilities
        .as_ref()
        .and_then(|can| can.r#type.as_deref());
    model.policy["state"] != "disabled" && kind.is_none_or(|kind| kind == "chat")
}

/// What to expect of a model that is not on the list.
pub fn assumed(name: &ModelName) -> ModelInfo {
    let format = usual(&name.0);
    ModelInfo {
        name: name.clone(),
        label: name.0.clone(),
        context_window: Tokens(WINDOW),
        max_output: Tokens(LONGEST_REPLY),
        can: Abilities {
            use_tools: true,
            use_several_tools: true,
            // Asking an older model to think is refused.
            think: format != DataFormat::ChatCompletions,
            answer_in_json: true,
            see_pictures: false,
            run_own_tools: false,
        },
        efforts: vec![Effort::Low, Effort::Medium, Effort::High],
        route: Some(format.name().into()),
    }
}

fn info(listed: Listed) -> ModelInfo {
    let mut info = assumed(&ModelName(listed.id));
    let Capabilities {
        limits, supports, ..
    } = listed.capabilities.unwrap_or_default();
    let (limits, supports) = (limits.unwrap_or_default(), supports.unwrap_or_default());
    let is_adaptive = supports.adaptive_thinking == Some(true);
    if let Some(label) = listed.name {
        info.label = label;
    }
    if let Some(window) = limits.max_context_window_tokens {
        info.context_window = Tokens(window);
    }
    if let Some(longest) = limits.max_output_tokens {
        info.max_output = Tokens(longest);
    }
    info.can.use_tools = supports.tool_calls.unwrap_or(true);
    info.can.use_several_tools = supports.parallel_tool_calls.unwrap_or(true);
    info.can.see_pictures = supports.vision == Some(true);
    let only_budget = !is_adaptive && supports.max_thinking_budget.is_some();
    let thinking = if only_budget {
        ClaudeThinking::Budget
    } else {
        ClaudeThinking::Adaptive
    };
    if let Some(format) = best(&listed.supported_endpoints, thinking) {
        info.route = Some(format.name().into());
    }
    let named = supports.reasoning_effort.iter().flatten();
    let efforts: Vec<_> = named.filter_map(|name| Effort::named(name)).collect();
    info.can.think = !efforts.is_empty() || is_adaptive || only_budget;
    if !efforts.is_empty() {
        info.efforts = efforts;
    } else if !info.can.think {
        info.efforts.clear();
    }
    info
}
