//! Reads an answer.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{HiddenThought, OPEN_THINKING};
use crate::{
    models::{
        formats::{
            errors::stream_error,
            kept::Owner,
            pieces::{call_id, ended_early, json, text, tokens, OpenCall},
        },
        Ending, ReplyDecoder, WireFrame,
    },
    protocol::{Cost, IntegrationName, ModelError, ModelInfo, ReplyEvent, StopReason, Usage},
};

/// Reads one answer.
pub struct ChatDecoder {
    owner: Owner,
    /// The calls so far, by the number of their answer and their own. Copilot may spread one reply over several answers.
    calls: BTreeMap<(u64, u64), OpenCall>,
    thought: HiddenThought,
    stop: Option<StopReason>,
}

impl ChatDecoder {
    /// Reads an answer of this model.
    pub fn new(integration: &IntegrationName, info: &ModelInfo) -> Self {
        Self {
            owner: Owner::new(integration, info),
            calls: BTreeMap::new(),
            thought: HiddenThought::default(),
            stop: None,
        }
    }

    fn choice(&mut self, choice: &Value) -> Vec<ReplyEvent> {
        let delta = &choice["delta"];
        let mut events = Vec::new();
        // Each provider has its own name for shown thinking.
        let names = ["reasoning_text", OPEN_THINKING, "reasoning"];
        let (thinking, said) = content(&delta["content"]);
        let mut all = names.map(|name| text(&delta[name])).into_iter();
        let thinking = all.find(|text| !text.is_empty()).unwrap_or(thinking);
        self.thought.is_open |= !text(&delta[OPEN_THINKING]).is_empty();
        for detail in delta["reasoning_details"].as_array().into_iter().flatten() {
            self.thought.add_detail(detail);
        }
        if !thinking.is_empty() {
            self.thought.text.push_str(&thinking);
            events.push(ReplyEvent::Thinking(thinking));
        }
        if let Some(opaque) = delta["reasoning_opaque"].as_str() {
            self.thought.opaque = opaque.into();
        }
        if !said.is_empty() {
            events.push(ReplyEvent::Text(said));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let answer = choice["index"].as_u64().unwrap_or_default();
            events.extend(self.call_piece(answer, call));
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            events.extend(self.ended(reason));
        }
        events
    }

    fn call_piece(&mut self, answer: u64, piece: &Value) -> Vec<ReplyEvent> {
        let place = (answer, piece["index"].as_u64().unwrap_or_default());
        let function = &piece["function"];
        let mut events = Vec::new();
        let open = self.calls.entry(place).or_insert_with(|| {
            let new = OpenCall {
                call: call_id(&piece["id"]),
                name: text(&function["name"]),
                arguments: String::new(),
            };
            events.push(ReplyEvent::ToolCallStarted {
                call: new.call.clone(),
                name: new.name.clone(),
            });
            new
        });
        let more = text(&function["arguments"]);
        if !more.is_empty() {
            open.arguments.push_str(&more);
            events.push(ReplyEvent::ToolCallArguments {
                call: open.call.clone(),
                piece: more,
            });
        }
        events
    }

    /// Nothing says that a single call is complete, only that the answer is.
    fn ended(&mut self, reason: &str) -> Vec<ReplyEvent> {
        let calls = std::mem::take(&mut self.calls).into_values();
        let events: Vec<_> = calls
            .map(|call| ReplyEvent::ToolCallReady(call.ready()))
            .collect();
        let had_calls = self.stop == Some(StopReason::ToolCalls);
        self.stop = Some(match reason {
            "length" | "model_length" => StopReason::OutputLimit,
            "content_filter" => StopReason::Refused,
            // Some providers say "stop" also after calls.
            "stop" | "tool_calls" if had_calls || !events.is_empty() => StopReason::ToolCalls,
            "stop" | "tool_calls" => StopReason::Finished,
            other => StopReason::Other(other.into()),
        });
        events
    }
}

/// Thinking and text. Mistral sends a list with both; everybody else only a text.
fn content(content: &Value) -> (String, String) {
    let Some(parts) = content.as_array() else {
        return (String::new(), text(content));
    };
    let thoughts = parts.iter().filter_map(|part| part["thinking"].as_array());
    let thoughts = thoughts.flatten().map(|part| text(&part["text"]));
    let said = parts.iter().map(|part| text(&part["text"]));
    (thoughts.collect(), said.collect())
}

/// Only OpenRouter tells the cost, in dollars.
fn cost(dollars: &Value) -> Option<Cost> {
    let millionths = dollars.as_f64()? * 1_000_000.0;
    Some(Cost(millionths.round() as u64))
}

impl ReplyDecoder for ChatDecoder {
    fn feed(&mut self, frame: &WireFrame) -> Result<Vec<ReplyEvent>, ModelError> {
        let Some(data) = json(frame)? else {
            return Ok(Vec::new());
        };
        if data["error"].is_object() {
            return Err(stream_error(&data));
        }
        let choices = data["choices"].as_array().into_iter().flatten();
        let mut events: Vec<_> = choices.flat_map(|choice| self.choice(choice)).collect();
        let usage = &data["usage"];
        if usage.is_object() {
            events.push(ReplyEvent::Usage(Usage {
                input: tokens(&usage["prompt_tokens"]),
                cached: tokens(&usage["prompt_tokens_details"]["cached_tokens"]),
                output: tokens(&usage["completion_tokens"]),
                thinking: tokens(&usage["completion_tokens_details"]["reasoning_tokens"]),
                cost: cost(&usage["cost"]),
            }));
        }
        Ok(events)
    }

    fn finish(self: Box<Self>) -> Result<Ending, ModelError> {
        let Self {
            owner,
            thought,
            stop,
            ..
        } = *self;
        let stop = stop.ok_or_else(ended_early)?;
        // How Mistral says that it broke, and then DeepSeek.
        let broke = ["error", "insufficient_system_resource", "aborted"];
        if matches!(&stop, StopReason::Other(why) if broke.contains(&why.as_str())) {
            return Err(ended_early());
        }
        let kept = thought.is_needed().then(|| owner.keep(thought));
        Ok(Ending {
            stop,
            keep: kept.transpose()?,
        })
    }
}
