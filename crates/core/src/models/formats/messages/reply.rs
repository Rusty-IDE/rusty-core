//! Reads an answer.

use std::collections::HashMap;

use serde_json::Value;

use crate::{
    models::{
        formats::{
            errors::stream_error,
            kept::Owner,
            pieces::{call_id, ended_early, json, text, tokens, OpenCall},
        },
        Ending, ReplyDecoder, WireFrame,
    },
    protocol::{IntegrationName, ModelError, ModelInfo, ReplyEvent, StopReason, Tokens, Usage},
};

/// Reads one answer. It comes in blocks, each with a number.
pub struct MessagesDecoder {
    owner: Owner,
    calls: HashMap<u64, OpenCall>,
    /// Blocks of thinking that are still arriving.
    thoughts: HashMap<u64, Value>,
    /// Those that are complete, exactly as they arrived.
    thinking: Vec<Value>,
    usage: Usage,
    stop: Option<StopReason>,
}

impl MessagesDecoder {
    /// Reads an answer of this model.
    pub fn new(integration: &IntegrationName, info: &ModelInfo) -> Self {
        Self {
            owner: Owner::new(integration, info),
            calls: HashMap::new(),
            thoughts: HashMap::new(),
            thinking: Vec::new(),
            usage: Usage::default(),
            stop: None,
        }
    }

    fn block_began(&mut self, data: &Value) -> Option<ReplyEvent> {
        let block = &data["content_block"];
        match block["type"].as_str()? {
            "thinking" | "redacted_thinking" => {
                self.thoughts.insert(place(data), block.clone());
                let is_next = !self.thinking.is_empty();
                is_next.then(|| ReplyEvent::Thinking("\n\n".into()))
            }
            "tool_use" => {
                let call = OpenCall {
                    call: call_id(&block["id"]),
                    name: text(&block["name"]),
                    arguments: String::new(),
                };
                let started = ReplyEvent::ToolCallStarted {
                    call: call.call.clone(),
                    name: call.name.clone(),
                };
                self.calls.insert(place(data), call);
                Some(started)
            }
            _ => None,
        }
    }

    fn block_grew(&mut self, data: &Value) -> Option<ReplyEvent> {
        let delta = &data["delta"];
        match delta["type"].as_str()? {
            "text_delta" => Some(ReplyEvent::Text(text(&delta["text"]))),
            "thinking_delta" => {
                let more = text(&delta["thinking"]);
                let thought = self.thoughts.get_mut(&place(data))?;
                thought["thinking"] = (text(&thought["thinking"]) + &more).into();
                (!more.is_empty()).then_some(ReplyEvent::Thinking(more))
            }
            "signature_delta" => {
                let thought = self.thoughts.get_mut(&place(data))?;
                thought["signature"] = delta["signature"].clone();
                None
            }
            "input_json_delta" => {
                let call = self.calls.get_mut(&place(data))?;
                let piece = text(&delta["partial_json"]);
                call.arguments.push_str(&piece);
                Some(ReplyEvent::ToolCallArguments {
                    call: call.call.clone(),
                    piece,
                })
            }
            _ => None,
        }
    }

    fn block_ended(&mut self, data: &Value) -> Option<ReplyEvent> {
        self.thinking.extend(self.thoughts.remove(&place(data)));
        let call = self.calls.remove(&place(data))?;
        Some(ReplyEvent::ToolCallReady(call.ready()))
    }

    /// Each report holds the totals so far, but not always all of them.
    fn used(&mut self, usage: &Value) -> ReplyEvent {
        // Anthropic counts what came from the cache, or went into it, apart from the rest.
        let cached = tokens(&usage["cache_read_input_tokens"]);
        let written = tokens(&usage["cache_creation_input_tokens"]);
        if let Some(Tokens(rest)) = tokens(&usage["input_tokens"]) {
            let more = cached.unwrap_or_default().0 + written.unwrap_or_default().0;
            self.usage.input = Some(Tokens(rest + more));
            self.usage.cached = cached;
        }
        self.usage.output = tokens(&usage["output_tokens"]).or(self.usage.output);
        let thinking = tokens(&usage["output_tokens_details"]["thinking_tokens"]);
        self.usage.thinking = thinking.or(self.usage.thinking);
        ReplyEvent::Usage(self.usage.clone())
    }
}

impl ReplyDecoder for MessagesDecoder {
    fn feed(&mut self, frame: &WireFrame) -> Result<Vec<ReplyEvent>, ModelError> {
        let Some(data) = json(frame)? else {
            return Ok(Vec::new());
        };
        let event = match data["type"].as_str().unwrap_or_default() {
            "message_start" => Some(self.used(&data["message"]["usage"])),
            "content_block_start" => self.block_began(&data),
            "content_block_delta" => self.block_grew(&data),
            "content_block_stop" => self.block_ended(&data),
            "message_delta" => {
                self.stop = data["delta"]["stop_reason"].as_str().map(stop_reason);
                Some(self.used(&data["usage"]))
            }
            "error" => return Err(stream_error(&data)),
            _ => None,
        };
        Ok(event.into_iter().collect())
    }

    fn finish(self: Box<Self>) -> Result<Ending, ModelError> {
        let Self {
            owner,
            thinking,
            stop,
            ..
        } = *self;
        let stop = stop.ok_or_else(ended_early)?;
        let kept = (!thinking.is_empty()).then(|| owner.keep(thinking));
        Ok(Ending {
            stop,
            keep: kept.transpose()?,
        })
    }
}

fn place(data: &Value) -> u64 {
    data["index"].as_u64().unwrap_or_default()
}

fn stop_reason(name: &str) -> StopReason {
    match name {
        "end_turn" | "stop_sequence" => StopReason::Finished,
        "tool_use" => StopReason::ToolCalls,
        "max_tokens" | "model_context_window_exceeded" => StopReason::OutputLimit,
        "refusal" => StopReason::Refused,
        other => StopReason::Other(other.into()),
    }
}
