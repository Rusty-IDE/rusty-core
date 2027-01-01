//! The models of an account.

use serde::Deserialize;
use serde_json::Value;

use crate::{
    models::ModelList,
    protocol::{Abilities, Detail, Effort, ModelError, ModelInfo, ModelName, Tokens},
};

/// The smallest window of any Codex model so far. Used for a model that is not on the list.
const SMALLEST_WINDOW: u64 = 272_000;

/// Codex does not say how long a reply can be. The IDE has worked with this number.
const LONGEST_REPLY: u64 = 128_000;

#[derive(Deserialize)]
struct Listed {
    slug: String,
    display_name: Option<String>,
    /// The window the Codex program uses.
    context_window: Option<u64>,
    /// The window the account may use.
    max_context_window: Option<u64>,
    #[serde(default)]
    supported_reasoning_levels: Vec<ReasoningLevel>,
    supports_parallel_tool_calls: Option<bool>,
    /// What it reads. A model from before this was told reads text and pictures.
    input_modalities: Option<Vec<String>>,
    visibility: Option<String>,
    #[serde(default)]
    priority: i64,
}

#[derive(Deserialize)]
struct ReasoningLevel {
    effort: String,
}

/// Reads the list. A model we cannot read is left out, so that one new field does not hide all of them.
pub fn read(answer: &Value) -> Result<ModelList, ModelError> {
    let all = answer["models"].as_array().ok_or_else(|| {
        ModelError::BadReply(Detail {
            text: "the list of models has an unknown form".into(),
        })
    })?;
    let read = all
        .iter()
        .filter_map(|model| Listed::deserialize(model).ok());
    let is_shown = |model: &Listed| model.visibility.as_deref() == Some("list");
    let mut shown: Vec<_> = read.filter(is_shown).collect();
    shown.sort_by_key(|model| model.priority);
    let models: Vec<_> = shown.into_iter().map(info).collect();
    Ok(ModelList {
        suggested: models.first().map(|model| model.name.clone()),
        models,
    })
}

/// What to expect of a model that is not on the list.
pub fn assumed(name: &ModelName) -> ModelInfo {
    ModelInfo {
        name: name.clone(),
        label: name.0.clone(),
        context_window: Tokens(SMALLEST_WINDOW),
        max_output: Tokens(LONGEST_REPLY),
        can: Abilities {
            use_tools: true,
            use_several_tools: true,
            think: true,
            answer_in_json: true,
            see_pictures: true,
            run_own_tools: false,
        },
        efforts: vec![Effort::Low, Effort::Medium, Effort::High],
        route: None,
    }
}

fn info(listed: Listed) -> ModelInfo {
    let mut info = assumed(&ModelName(listed.slug));
    if let Some(label) = listed.display_name {
        info.label = label;
    }
    if let Some(window) = listed.max_context_window.or(listed.context_window) {
        info.context_window = Tokens(window);
    }
    info.can.use_several_tools = listed.supports_parallel_tool_calls.unwrap_or(true);
    if let Some(read) = listed.input_modalities {
        info.can.see_pictures = read.iter().any(|kind| kind == "image");
    }
    let levels = listed.supported_reasoning_levels.iter();
    info.efforts = levels
        .filter_map(|level| Effort::named(&level.effort))
        .collect();
    info.can.think = !info.efforts.is_empty();
    info
}
