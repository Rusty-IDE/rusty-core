//! Our input as a request.

use serde_json::{json, Value};

use super::HiddenThought;
use crate::{
    models::{
        formats::{
            kept::Owner,
            said::{as_address, Conversation, Said},
        },
        Adjustments,
    },
    protocol::{
        IntegrationName, ModelError, ModelInfo, ModelInput, Picture, Reply, ReplyFormat, ReplyPart,
        ToolArguments, ToolSpec,
    },
};

/// OpenAI refuses a lower limit for the length of a reply.
const SMALLEST_LIMIT: u64 = 16;

/// The body that every provider with this format accepts. `integration` says whose hidden thinking may go back.
///
/// The order is that of [`ModelInput`]: what never changes comes first, so the provider's cache covers it.
pub fn body(
    input: &ModelInput,
    info: &ModelInfo,
    adjustments: &Adjustments,
    integration: &IntegrationName,
) -> Result<Value, ModelError> {
    let instructions: Vec<_> = input
        .instructions
        .iter()
        .map(|part| part.text.as_str())
        .collect();
    let items = conversation(input, info, adjustments, &Owner::new(integration, info))?;
    let mut body = json!({
        "model": info.name.0,
        "instructions": instructions.join("\n\n"),
        "tools": input.tools.iter().map(tool).collect::<Vec<_>>(),
        "parallel_tool_calls": info.can.use_several_tools,
        "input": items,
        "prompt_cache_key": input.cache_key.0.to_string(),
        "stream": true,
        "store": false,
    });
    if info.can.think {
        // Without asking for a summary, the user sees nothing while the model thinks.
        body["reasoning"] = json!({ "summary": "auto" });
        // A model that cannot think refuses this.
        body["include"] = json!(["reasoning.encrypted_content"]);
        if let Some(effort) = input.settings.effort {
            body["reasoning"]["effort"] = effort.name().into();
        }
    }
    if let Some(most) = input.settings.max_output {
        body["max_output_tokens"] = most.0.max(SMALLEST_LIMIT).into();
    }
    if let ReplyFormat::Json { name, schema } = &input.settings.format {
        // Strict would refuse schemas with optional fields.
        body["text"] = json!({ "format": {
            "type": "json_schema", "name": name, "schema": schema, "strict": false,
        }});
    }
    Ok(body)
}

fn conversation(
    input: &ModelInput,
    info: &ModelInfo,
    adjustments: &Adjustments,
    owner: &Owner,
) -> Result<Vec<Value>, ModelError> {
    let conversation = Conversation::new(input, info, adjustments)?;
    let mut items = Vec::new();
    for (place, said) in conversation.items.iter().enumerate() {
        match said {
            Said::User(text) => items.push(user(text)),
            Said::Reply(reply) => {
                let kept = conversation.sends_thinking(place, adjustments);
                let kept: Option<Vec<_>> = kept.then(|| owner.kept(reply)).flatten();
                add_reply(&mut items, reply, &kept.unwrap_or_default());
            }
            Said::ToolResult {
                call,
                text,
                pictures,
            } => items.push(json!({
                "type": "function_call_output", "call_id": call.0, "output": output(text, pictures),
            })),
        }
    }
    Ok(items)
}

/// What a tool gave. Only a text, unless it took pictures.
fn output(text: &str, pictures: &[&Picture]) -> Value {
    if pictures.is_empty() {
        return text.into();
    }
    let text = json!({ "type": "input_text", "text": text });
    let pictures = pictures
        .iter()
        .map(|picture| json!({ "type": "input_image", "image_url": as_address(picture) }));
    std::iter::once(text).chain(pictures).collect()
}

fn user(text: &str) -> Value {
    json!({ "role": "user", "content": [{ "type": "input_text", "text": text }] })
}

fn tool(spec: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "name": spec.name.0,
        "description": spec.description,
        "parameters": spec.arguments,
        "strict": false,
    })
}

/// The reply as the model wrote it. Thinking that was shown is left out; the hidden form says more.
fn add_reply(items: &mut Vec<Value>, reply: &Reply, kept: &[HiddenThought]) {
    let thinking = |after_calls: usize| {
        let here = kept
            .iter()
            .filter(move |thought| thought.after_calls == after_calls);
        here.map(|thought| {
            json!({ "type": "reasoning", "summary": [], "encrypted_content": thought.encrypted })
        })
    };
    let mut calls = 0;
    items.extend(thinking(calls));
    for part in &reply.parts {
        match part {
            ReplyPart::Text(text) => items.push(json!({
                "type": "message", "role": "assistant",
                "content": [{ "type": "output_text", "text": text, "annotations": [] }],
            })),
            ReplyPart::Thinking(_) => {}
            ReplyPart::ToolCall(call) => {
                items.push(json!({
                    "type": "function_call", "call_id": call.call.0, "name": call.name,
                    "arguments": match &call.arguments {
                        ToolArguments::Json(arguments) => arguments.to_string(),
                        ToolArguments::Broken { text, .. } => text.clone(),
                    },
                }));
                calls += 1;
                items.extend(thinking(calls));
            }
        }
    }
}
