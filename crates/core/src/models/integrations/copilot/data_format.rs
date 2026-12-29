//! Which data format a model of Copilot uses, and where it is asked.

use serde_json::Value;

use crate::{
    models::formats::{messages::ClaudeThinking, DataFormat},
    protocol::ModelInfo,
};

/// The path after the address of the models.
pub fn path(format: DataFormat) -> &'static str {
    match format {
        DataFormat::Messages(_) => "/v1/messages",
        DataFormat::Responses => "/responses",
        DataFormat::ChatCompletions => "/chat/completions",
    }
}

/// The format of a model, from the list or else from its name.
pub fn format_of(info: &ModelInfo) -> DataFormat {
    DataFormat::saved(info).unwrap_or_else(|| usual(&info.name.0))
}

/// The best of the formats a model accepts. The first two bring its hidden thinking back to it.
pub fn best(accepted: &Value, thinking: ClaudeThinking) -> Option<DataFormat> {
    let accepted = accepted.as_array()?;
    let by_choice = [
        DataFormat::Messages(thinking),
        DataFormat::Responses,
        DataFormat::ChatCompletions,
    ];
    let mut by_choice = by_choice.into_iter();
    by_choice.find(|format| accepted.iter().any(|accepted| accepted == path(*format)))
}

/// What a model with this name used so far. Claude without the list spoke Chat Completions.
pub fn usual(name: &str) -> DataFormat {
    let version = name.strip_prefix("gpt-").unwrap_or_default();
    let version = version.split(['.', '-']).next().unwrap_or_default();
    if version.parse().is_ok_and(|version: u32| version >= 5) && !name.starts_with("gpt-5-mini") {
        DataFormat::Responses
    } else {
        DataFormat::ChatCompletions
    }
}
