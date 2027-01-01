//! Our input as a request.

use serde_json::{json, Value};

use super::{HiddenThought, OPEN_THINKING};
use crate::{
    models::{
        formats::{
            kept::Owner,
            said::{as_address, instructions, schema_setting, Conversation, Said},
        },
        Adjustments,
    },
    protocol::{
        IntegrationName, ModelError, ModelInfo, ModelInput, Picture, Reply, ToolArguments,
        ToolCallRequest, ToolSpec,
    },
};

/// The body that every provider with this format accepts. `integration` says whose hidden thinking may go back.
pub fn body(
    input: &ModelInput,
    info: &ModelInfo,
    adjustments: &Adjustments,
    integration: &IntegrationName,
) -> Result<Value, ModelError> {
    let longest = input.settings.max_output.unwrap_or(info.max_output);
    let longest = adjustments
        .max_output
        .map_or(longest, |most| most.min(longest));
    let mut body = json!({
        "model": info.name.0,
        "messages": messages(input, info, adjustments, &Owner::new(integration, info))?,
        "max_tokens": longest.0,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if !input.tools.is_empty() {
        body["tools"] = input.tools.iter().map(tool).collect();
    }
    if let Some(effort) = input.settings.effort.filter(|_| info.can.think) {
        body["reasoning_effort"] = effort.name().into();
    }
    if let Some((name, schema)) = schema_setting(input, adjustments) {
        // Strict would refuse schemas with optional fields.
        let schema = json!({ "name": name, "schema": schema, "strict": false });
        body["response_format"] = json!({ "type": "json_schema", "json_schema": schema });
    }
    Ok(body)
}

/// The conversation. A result can only be text here, so its pictures follow as a message of their own, after all results of
/// the same reply.
fn messages(
    input: &ModelInput,
    info: &ModelInfo,
    adjustments: &Adjustments,
    owner: &Owner,
) -> Result<Vec<Value>, ModelError> {
    let instructions = instructions(input, adjustments);
    let mut messages = vec![json!({ "role": "system", "content": instructions.join("\n\n") })];
    let conversation = Conversation::new(input, info, adjustments)?;
    let mut seen: Vec<&Picture> = Vec::new();
    for (place, said) in conversation.items.iter().enumerate() {
        if !matches!(said, Said::ToolResult { .. }) {
            messages.extend(shown(&mut seen));
        }
        messages.push(match said {
            Said::User(text) => json!({ "role": "user", "content": text }),
            Said::ToolResult {
                call,
                text,
                pictures,
            } => {
                seen.extend(pictures);
                json!({ "role": "tool", "tool_call_id": call.0, "content": text })
            }
            Said::Reply(reply) => {
                let kept = conversation.sends_thinking(place, adjustments);
                message(reply, kept.then(|| owner.kept(reply)).flatten())
            }
        });
    }
    messages.extend(shown(&mut seen));
    Ok(messages)
}

/// A message with these pictures, which are then shown. `None` when there are none.
fn shown(pictures: &mut Vec<&Picture>) -> Option<Value> {
    if pictures.is_empty() {
        return None;
    }
    let about = "The pictures that the tools above took, in the same order:";
    let text = json!({ "type": "text", "text": about });
    let pictures = pictures
        .drain(..)
        .map(|picture| json!({ "type": "image_url", "image_url": { "url": as_address(picture) } }));
    let content: Vec<_> = std::iter::once(text).chain(pictures).collect();
    Some(json!({ "role": "user", "content": content }))
}

fn message(reply: &Reply, thought: Option<HiddenThought>) -> Value {
    let mut message = json!({ "role": "assistant", "content": reply.text() });
    let calls: Vec<_> = reply.tool_calls().iter().map(call).collect();
    if !calls.is_empty() {
        message["tool_calls"] = calls.into();
    }
    match thought {
        None => {}
        Some(thought) if thought.is_open => message[OPEN_THINKING] = thought.text.into(),
        Some(thought) if !thought.details.is_empty() => {
            message["reasoning_details"] = thought.details.into();
        }
        Some(HiddenThought { text, opaque, .. }) => {
            message["reasoning_text"] = text.into();
            message["reasoning_opaque"] = opaque.into();
        }
    }
    message
}

fn call(request: &ToolCallRequest) -> Value {
    let arguments = match &request.arguments {
        ToolArguments::Json(arguments) => arguments.to_string(),
        ToolArguments::Broken { text, .. } => text.clone(),
    };
    let function = json!({ "name": request.name, "arguments": arguments });
    json!({ "id": request.call.0, "type": "function", "function": function })
}

fn tool(spec: &ToolSpec) -> Value {
    json!({ "type": "function", "function": {
        "name": spec.name.0,
        "description": spec.description,
        "parameters": spec.arguments,
    }})
}
