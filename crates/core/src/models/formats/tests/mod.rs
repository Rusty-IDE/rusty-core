//! What the tests of the formats and of sending start from.

mod chat_completions;
mod errors;
mod messages;
mod pictures;
mod reply;
mod request;
mod said;

use serde_json::{json, Value};
use uuid::Uuid;

use crate::models::{Ending, ReplyDecoder, WireFrame};
use crate::protocol::{
    Abilities, AskedBy, CallId, ConversationId, Effort, Entry, Fact, HistoryItem, IntegrationName,
    MessagePart, ModelError, ModelInfo, ModelInput, ModelName, PartName, ProviderData, Reply,
    ReplyEvent, ReplyFormat, ReplyPart, ReplySettings, Section, StopReason, Timeout, Tokens,
    ToolArguments, ToolCallRequest, ToolName, ToolOutcome, ToolSpec, Usage, UserMessage,
};
use crate::test_support::fake_browser::picture;

/// A model for tests of this module and of sending.
pub fn info() -> ModelInfo {
    ModelInfo {
        name: ModelName("gpt".into()),
        label: "GPT".into(),
        context_window: Tokens(100_000),
        max_output: Tokens(8_000),
        can: Abilities {
            use_several_tools: true,
            think: true,
            ..Abilities::default()
        },
        efforts: vec![],
        route: None,
    }
}

/// An input with this history.
pub fn input(history: Vec<HistoryItem>) -> ModelInput {
    let section = |name: &str, text: &str| Section {
        name: PartName(name.into()),
        text: text.into(),
    };
    ModelInput {
        instructions: vec![section("base", "Be good."), section("skill", "Build.")],
        tools: vec![],
        history,
        changing: vec![section("todos", "one open")],
        settings: ReplySettings {
            max_output: Some(Tokens(500)),
            effort: Some(Effort::ExtraHigh),
            format: ReplyFormat::Text,
        },
        cache_key: ConversationId(Uuid::from_u128(2)),
        asked_by: AskedBy::Agent,
    }
}

/// A message of the user.
pub fn user(text: &str) -> HistoryItem {
    HistoryItem::Entry(Entry::User(UserMessage {
        parts: vec![MessagePart::Text(text.into())],
    }))
}

/// A piece of text as OpenAI sends it.
pub fn text(delta: &str) -> String {
    json!({ "type": "response.output_text.delta", "delta": delta }).to_string()
}

/// The end of an answer as OpenAI sends it.
pub fn done() -> String {
    let usage = json!({
        "input_tokens": 10, "input_tokens_details": { "cached_tokens": 4 },
        "output_tokens": 6, "output_tokens_details": { "reasoning_tokens": 2 },
    });
    json!({ "type": "response.completed", "response": { "usage": usage } }).to_string()
}

/// Feeds all pieces to a decoder.
fn read_all(
    mut decoder: impl ReplyDecoder,
    frames: &[Value],
) -> (Vec<ReplyEvent>, Result<Ending, ModelError>) {
    let mut events = Vec::new();
    for frame in frames {
        let frame = WireFrame {
            event: None,
            data: frame.to_string(),
        };
        events.extend(decoder.feed(&frame).expect("a known piece"));
    }
    (events, Box::new(decoder).finish())
}

fn read_tool() -> ToolSpec {
    ToolSpec {
        name: ToolName("read".into()),
        description: "Reads.".into(),
        arguments: json!({ "type": "object" }),
        access: vec![],
        extra_access: vec![],
        timeout: Timeout::None,
        old_names: vec![],
    }
}

/// The result of a call.
fn result(call: &str, text: &str) -> HistoryItem {
    HistoryItem::Entry(Entry::ToolResult {
        call: CallId(call.into()),
        outcome: ToolOutcome::Done {
            text: text.into(),
            facts: vec![],
        },
    })
}

/// The result of a call that took a picture.
pub fn photo(call: &str, text: &str) -> HistoryItem {
    HistoryItem::Entry(Entry::ToolResult {
        call: CallId(call.into()),
        outcome: ToolOutcome::Done {
            text: text.into(),
            facts: vec![Fact::PictureTaken(picture(100, 100))],
        },
    })
}

/// The same reply with other hidden thinking.
fn with_thinking(integration: &str, thinking: &Value) -> HistoryItem {
    let HistoryItem::Entry(Entry::Reply(mut reply)) = thoughtful_reply() else {
        unreachable!("it is a reply");
    };
    reply.keep = Some(ProviderData {
        integration: IntegrationName(integration.into()),
        data: json!({ "model": "gpt", "thinking": thinking }),
    });
    HistoryItem::Entry(Entry::Reply(reply))
}

fn call(id: &str, arguments: ToolArguments) -> ReplyPart {
    ReplyPart::ToolCall(ToolCallRequest {
        call: CallId(id.into()),
        name: "read".into(),
        arguments,
    })
}

/// A reply that thought before and between its calls.
pub fn thoughtful_reply() -> HistoryItem {
    let broken = ToolArguments::Broken {
        text: "{\"a\"".into(),
        problem: "cut".into(),
    };
    HistoryItem::Entry(Entry::Reply(Reply {
        parts: vec![
            ReplyPart::Thinking("shown thought".into()),
            ReplyPart::Text("I read.".into()),
            call("c1", ToolArguments::Json(json!({ "path": "a" }))),
            call("c2", broken),
        ],
        stop: StopReason::ToolCalls,
        usage: Usage::default(),
        keep: Some(ProviderData {
            integration: IntegrationName("codex".into()),
            data: json!({ "model": "gpt", "thinking": [
                { "after_calls": 0, "encrypted": "secret thought" },
                { "after_calls": 1, "encrypted": "password=hunter2secret" },
            ]}),
        }),
    }))
}
