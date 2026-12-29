//! Reads an answer.

use std::collections::HashMap;

use serde_json::Value;

use super::HiddenThought;
use crate::{
    models::{
        formats::{
            errors::stream_error,
            kept::Owner,
            pieces::{call_id, ended_early, json, text, tokens, OpenCall},
        },
        Ending, ReplyDecoder, WireFrame,
    },
    protocol::{CallId, IntegrationName, ModelError, ModelInfo, ReplyEvent, StopReason, Usage},
};

/// Reads one answer.
pub struct ResponsesDecoder {
    owner: Owner,
    thinking: Vec<HiddenThought>,
    /// The calls that began, by their place in the answer.
    open: HashMap<u64, CallId>,
    calls: usize,
    /// Whether the last thing shown was text. A second message then begins a new paragraph.
    in_text: bool,
    refused: bool,
    stop: Option<StopReason>,
}

impl ResponsesDecoder {
    /// Reads an answer of this model.
    pub fn new(integration: &IntegrationName, info: &ModelInfo) -> Self {
        Self {
            owner: Owner::new(integration, info),
            thinking: Vec::new(),
            open: HashMap::new(),
            calls: 0,
            in_text: false,
            refused: false,
            stop: None,
        }
    }

    /// Something new begins.
    fn began(&mut self, data: &Value) -> Vec<ReplyEvent> {
        let item = &data["item"];
        match item["type"].as_str() {
            Some("message") if self.in_text => vec![ReplyEvent::Text("\n\n".into())],
            Some("function_call") => {
                let call = call_id(&item["call_id"]);
                self.open.insert(place(data), call.clone());
                vec![ReplyEvent::ToolCallStarted {
                    call,
                    name: text(&item["name"]),
                }]
            }
            _ => Vec::new(),
        }
    }

    /// Something is complete.
    fn ended(&mut self, data: &Value) -> Vec<ReplyEvent> {
        let item = &data["item"];
        match item["type"].as_str() {
            Some("reasoning") => {
                if let Some(encrypted) = item["encrypted_content"].as_str() {
                    self.thinking.push(HiddenThought {
                        after_calls: self.calls,
                        encrypted: encrypted.into(),
                    });
                }
                Vec::new()
            }
            Some("function_call") => {
                let call = self.open.remove(&place(data));
                self.calls += 1;
                self.in_text = false;
                let call = OpenCall {
                    call: call.unwrap_or_else(|| call_id(&item["call_id"])),
                    name: text(&item["name"]),
                    arguments: text(&item["arguments"]),
                };
                vec![ReplyEvent::ToolCallReady(call.ready())]
            }
            _ => Vec::new(),
        }
    }

    fn arguments_piece(&self, data: &Value) -> Vec<ReplyEvent> {
        let call = self.open.get(&place(data)).cloned();
        let piece = |call| ReplyEvent::ToolCallArguments {
            call,
            piece: text(&data["delta"]),
        };
        call.map(piece).into_iter().collect()
    }

    /// The whole answer is over.
    fn over(&mut self, response: &Value) -> Vec<ReplyEvent> {
        let cut_off = response["incomplete_details"]["reason"].as_str();
        self.stop = Some(match cut_off {
            Some("max_output_tokens") => StopReason::OutputLimit,
            Some("content_filter") => StopReason::Refused,
            Some(other) => StopReason::Other(other.into()),
            None if self.refused => StopReason::Refused,
            None if self.calls > 0 => StopReason::ToolCalls,
            None => StopReason::Finished,
        });
        let usage = &response["usage"];
        vec![ReplyEvent::Usage(Usage {
            input: tokens(&usage["input_tokens"]),
            cached: tokens(&usage["input_tokens_details"]["cached_tokens"]),
            output: tokens(&usage["output_tokens"]),
            thinking: tokens(&usage["output_tokens_details"]["reasoning_tokens"]),
            cost: None,
        })]
    }
}

impl ReplyDecoder for ResponsesDecoder {
    fn feed(&mut self, frame: &WireFrame) -> Result<Vec<ReplyEvent>, ModelError> {
        let Some(data) = json(frame)? else {
            return Ok(Vec::new());
        };
        Ok(match data["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" => {
                self.in_text = true;
                vec![ReplyEvent::Text(text(&data["delta"]))]
            }
            "response.refusal.delta" => {
                self.refused = true;
                vec![ReplyEvent::Text(text(&data["delta"]))]
            }
            "response.reasoning_text.delta" | "response.reasoning_summary_text.delta" => {
                self.in_text = false;
                vec![ReplyEvent::Thinking(text(&data["delta"]))]
            }
            "response.reasoning_summary_part.added" if data["summary_index"].as_u64() > Some(0) => {
                vec![ReplyEvent::Thinking("\n\n".into())]
            }
            "response.output_item.added" => self.began(&data),
            "response.function_call_arguments.delta" => self.arguments_piece(&data),
            "response.output_item.done" => self.ended(&data),
            "response.completed" | "response.incomplete" => self.over(&data["response"]),
            "response.failed" => return Err(stream_error(&data["response"])),
            "error" => return Err(stream_error(&data)),
            // Providers add new kinds all the time. They are for programs that know them.
            _ => Vec::new(),
        })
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
    data["output_index"].as_u64().unwrap_or_default()
}
