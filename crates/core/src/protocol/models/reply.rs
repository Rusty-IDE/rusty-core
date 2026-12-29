//! What a model answers, in one form for every provider.

use serde::{Deserialize, Serialize};

use crate::protocol::{CallId, IntegrationName, Reason, Usage};

/// A piece of a reply, sent while the model is still writing.
///
/// Text arrives in order. Each tool call becomes ready exactly once.
#[derive(Debug, Clone, PartialEq)]
pub enum ReplyEvent {
    /// More text.
    Text(String),
    /// More thinking that may be shown.
    Thinking(String),
    /// The model began a tool call.
    ToolCallStarted {
        /// The call.
        call: CallId,
        /// The tool, as the model named it.
        name: String,
    },
    /// More of a tool call's arguments. Some providers send none and only the complete call.
    ToolCallArguments {
        /// The call.
        call: CallId,
        /// The next piece of JSON text.
        piece: String,
    },
    /// A tool call is complete.
    ToolCallReady(ToolCallRequest),
    /// What the call used so far. A total, never an addition.
    Usage(Usage),
    /// The reply starts again from the beginning after a problem. Discard everything it has shown.
    Restarted {
        /// What happened, for people, such as "connection lost".
        reason: Reason,
    },
}

/// A complete reply, or the part that arrived before the user stopped it. Holds everything its events showed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// Text, thinking and tool calls, in order.
    pub parts: Vec<ReplyPart>,
    /// Why the model stopped.
    pub stop: StopReason,
    /// What it used.
    pub usage: Usage,
    /// Data the provider wants back with the next request.
    pub keep: Option<ProviderData>,
}

impl Reply {
    /// The text for the user, without thinking and tool calls.
    pub fn text(&self) -> String {
        let text_of = |part: &ReplyPart| match part {
            ReplyPart::Text(text) => Some(text.clone()),
            ReplyPart::Thinking(_) | ReplyPart::ToolCall(_) => None,
        };
        self.parts.iter().filter_map(text_of).collect()
    }

    /// The tools the model wants to use, in order.
    pub fn tool_calls(&self) -> Vec<ToolCallRequest> {
        let call_in = |part: &ReplyPart| match part {
            ReplyPart::ToolCall(call) => Some(call.clone()),
            ReplyPart::Text(_) | ReplyPart::Thinking(_) => None,
        };
        self.parts.iter().filter_map(call_in).collect()
    }
}

/// One part of a reply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ReplyPart {
    /// Text for the user.
    Text(String),
    /// Thinking that may be shown.
    Thinking(String),
    /// A tool the model wants to use.
    ToolCall(ToolCallRequest),
}

/// A tool call as the model asked for it. Not checked yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCallRequest {
    /// The call.
    pub call: CallId,
    /// The tool, as the model named it. It may not exist.
    pub name: String,
    /// The arguments.
    pub arguments: ToolArguments,
}

/// The arguments of a tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToolArguments {
    /// Valid JSON. It may still not fit the tool. A bridge gives `{}` when a provider sends nothing for a call
    /// without arguments.
    Json(serde_json::Value),
    /// Not valid JSON. Kept as it came, never repaired by the bridge.
    Broken {
        /// What the model sent.
        text: String,
        /// Why it cannot be read.
        problem: String,
    },
}

/// Why a model stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopReason {
    /// It said everything it wanted to.
    Finished,
    /// It waits for tool results.
    ToolCalls,
    /// It reached its output limit, so the reply is cut off.
    OutputLimit,
    /// It or its provider refused to answer.
    Refused,
    /// The user stopped it. The text is what had arrived. It is saved, and the model is told that it was cut off.
    Stopped,
    /// A reason we do not know, in the provider's words. Treated as a problem, not as finished.
    Other(String),
}

/// Data only one provider understands, such as hidden thinking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderData {
    /// The integration it belongs to. No other one may receive it.
    pub integration: IntegrationName,
    /// The data, unchanged.
    pub data: serde_json::Value,
}
