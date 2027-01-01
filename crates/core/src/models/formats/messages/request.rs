//! Our input as a request.

use serde_json::{json, Map, Value};

use crate::{
    models::{
        formats::{
            kept::Owner,
            said::{instructions, schema_setting, Conversation, Said},
        },
        Adjustments, ThinkingForm,
    },
    protocol::{
        Effort, IntegrationName, ModelError, ModelInfo, ModelInput, Picture, Reply, ReplyPart,
        ToolArguments,
    },
};

/// How a Claude model is asked to think. A model knows only one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaudeThinking {
    /// It decides itself how much. Every model since Opus 4.6.
    Adaptive,
    /// We say how many tokens it may use for it.
    Budget,
}

impl ClaudeThinking {
    fn other(self) -> Self {
        match self {
            Self::Adaptive => Self::Budget,
            Self::Budget => Self::Adaptive,
        }
    }
}

/// The smallest budget for thinking, and the room that has to be left for the answer.
const SMALLEST_BUDGET: u64 = 1_024;

/// Anthropic advises against more than this, because the connection may end before the answer.
const LARGEST_BUDGET: u64 = 32_000;

/// The body that every provider with this format accepts. `integration` says whose hidden thinking may go back, and
/// `thinking` which form this model should know.
pub fn body(
    input: &ModelInput,
    info: &ModelInfo,
    adjustments: &Adjustments,
    integration: &IntegrationName,
    thinking: ClaudeThinking,
) -> Result<Value, ModelError> {
    let longest = input.settings.max_output.unwrap_or(info.max_output);
    let longest = adjustments
        .max_output
        .map_or(longest, |most| most.min(longest));
    let system = instructions(input, adjustments);
    let mut body = json!({
        "model": info.name.0,
        "system": system.iter().filter_map(|part| text(part)).collect::<Vec<_>>(),
        "messages": messages(input, info, adjustments, &Owner::new(integration, info))?,
        "max_tokens": longest.0,
        "stream": true,
    });
    if !input.tools.is_empty() {
        let tools = input.tools.iter().map(|tool| {
            json!({
                "name": tool.name.0,
                "description": tool.description,
                "input_schema": tool.arguments,
            })
        });
        body["tools"] = tools.collect();
    }
    if info.can.think {
        let thinking = match adjustments.thinking {
            ThinkingForm::Expected => thinking,
            ThinkingForm::Other => thinking.other(),
        };
        ask_to_think(&mut body, thinking, input.settings.effort, longest.0);
    }
    if let Some((_, schema)) = schema_setting(input, adjustments) {
        body["output_config"]["format"] = json!({ "type": "json_schema", "schema": schema });
    }
    mark_for_cache(&mut body);
    Ok(body)
}

/// The conversation. Everything the user, the tools and the core said between two replies becomes one message.
fn messages(
    input: &ModelInput,
    info: &ModelInfo,
    adjustments: &Adjustments,
    owner: &Owner,
) -> Result<Vec<Value>, ModelError> {
    let conversation = Conversation::new(input, info, adjustments)?;
    let mut messages: Vec<(&str, Vec<Value>)> = Vec::new();
    for (place, said) in conversation.items.iter().enumerate() {
        let (role, parts) = match said {
            Said::User(said) => ("user", text(said).into_iter().collect()),
            Said::ToolResult {
                call,
                text,
                pictures,
            } => {
                let id = accepted_id(&call.0);
                let content = result(text, pictures);
                let result =
                    json!({ "type": "tool_result", "tool_use_id": id, "content": content });
                ("user", vec![result])
            }
            Said::Reply(reply) => {
                let kept = conversation.sends_thinking(place, adjustments);
                let kept = kept.then(|| owner.kept(reply)).flatten();
                ("assistant", reply_parts(reply, kept.unwrap_or_default()))
            }
        };
        match messages.last_mut() {
            Some((last, all)) if *last == role => all.extend(parts),
            _ if parts.is_empty() => {}
            _ => messages.push((role, parts)),
        }
    }
    let message = |(role, content)| json!({ "role": role, "content": content });
    Ok(messages.into_iter().map(message).collect())
}

/// What a tool gave. Only a text, unless it took pictures.
fn result(said: &str, pictures: &[&Picture]) -> Value {
    if pictures.is_empty() {
        return said.into();
    }
    let pictures = pictures.iter().map(|picture| {
        json!({ "type": "image", "source": {
            "type": "base64",
            "media_type": picture.format.media_type(),
            "data": picture.data.base64(),
        }})
    });
    text(said).into_iter().chain(pictures).collect()
}

fn reply_parts(reply: &Reply, thinking: Vec<Value>) -> Vec<Value> {
    let said = reply.parts.iter().filter_map(|part| match part {
        ReplyPart::Text(said) => text(said),
        ReplyPart::Thinking(_) => None,
        ReplyPart::ToolCall(call) => {
            let input = match &call.arguments {
                ToolArguments::Json(Value::Object(fields)) => fields.clone(),
                // Only an object is accepted here.
                ToolArguments::Json(other) => Map::from_iter([("value".into(), other.clone())]),
                ToolArguments::Broken { text, .. } => {
                    Map::from_iter([("broken".into(), text.clone().into())])
                }
            };
            let id = accepted_id(&call.call.0);
            Some(json!({ "type": "tool_use", "id": id, "name": call.name, "input": input }))
        }
    });
    let said: Vec<_> = said.collect();
    // Thinking alone is not accepted as a reply.
    if said.is_empty() {
        return said;
    }
    thinking.into_iter().chain(said).collect()
}

/// `None` for a text without any words, which is refused.
fn text(text: &str) -> Option<Value> {
    (!text.trim().is_empty()).then(|| json!({ "type": "text", "text": text }))
}

/// An id may come from another provider, when the user changed the model.
fn accepted_id(id: &str) -> String {
    id.replace(
        |letter: char| !letter.is_ascii_alphanumeric() && letter != '-',
        "_",
    )
}

/// Newer models show nothing of their thinking unless they are asked for a summary.
fn ask_to_think(body: &mut Value, thinking: ClaudeThinking, effort: Option<Effort>, longest: u64) {
    if thinking == ClaudeThinking::Adaptive {
        body["thinking"] = json!({ "type": "adaptive", "display": "summarized" });
        if let Some(effort) = effort {
            body["output_config"] = json!({ "effort": effort.name() });
        }
        return;
    }
    let most = longest.saturating_sub(SMALLEST_BUDGET).min(LARGEST_BUDGET);
    let budget = match effort {
        None => return,
        Some(Effort::Low) => most / 4,
        Some(Effort::Medium) => most / 2,
        Some(Effort::High | Effort::ExtraHigh | Effort::Max) => most,
    };
    if budget >= SMALLEST_BUDGET {
        body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
    }
}

/// Claude caches only up to a mark. One is after the instructions, which covers the tools as well, and one after each of
/// the last two messages to the model: the older one is where the last call left its mark.
fn mark_for_cache(body: &mut Value) {
    let mark = |parts: &mut Value| {
        if let Some(last) = parts.as_array_mut().and_then(|parts| parts.last_mut()) {
            last["cache_control"] = json!({ "type": "ephemeral" });
        }
    };
    mark(&mut body["system"]);
    let messages = body["messages"].as_array_mut().into_iter().flatten().rev();
    let to_model = messages.filter(|message| message["role"] == "user");
    for message in to_model.take(2) {
        mark(&mut message["content"]);
    }
}
