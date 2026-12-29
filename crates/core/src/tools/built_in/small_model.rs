//! Asks a small, cheap model a question that code reads the answer to.

use std::time::Duration;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use tokio::time::timeout;

use crate::{
    protocol::{
        AskedBy, Entry, HistoryItem, MessagePart, Model, ModelInput, PartName, Reply, ReplyFormat,
        ReplySettings, RunScope, Section, StopReason, Tokens, UserMessage,
    },
    tools::typed_tool::schema_of,
};

/// How long the model may take. After that the tool goes on without it.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// The longest answer.
const MOST_OUTPUT: Tokens = Tokens(4096);

/// The answer, or why there is none. A caller must be able to go on without one.
///
/// The user sees nothing of it, because it is not a part of the chat.
pub(super) async fn ask<A: DeserializeOwned + JsonSchema>(
    model: &dyn Model,
    instructions: &str,
    question: String,
    scope: &RunScope,
) -> Result<A, String> {
    let format = if model.info().can.answer_in_json {
        ReplyFormat::Json {
            name: "answer".into(),
            schema: schema_of::<A>(),
        }
    } else {
        ReplyFormat::Text
    };
    let question = UserMessage {
        parts: vec![MessagePart::Text(question)],
    };
    let input = ModelInput {
        instructions: vec![Section {
            name: PartName("question".into()),
            text: instructions.into(),
        }],
        tools: Vec::new(),
        history: vec![HistoryItem::Entry(Entry::User(question))],
        changing: Vec::new(),
        settings: ReplySettings {
            max_output: Some(MOST_OUTPUT),
            effort: None,
            format,
        },
        cache_key: scope.conversation,
        asked_by: AskedBy::Agent,
    };
    let reply = timeout(LONGEST_WAIT, model.reply(&input, &scope.unseen())).await;
    let reply = reply.map_err(|_| "it took too long".to_owned())?;
    answer_in(&reply.map_err(|error| error.to_string())?)
}

/// Reads the JSON in a reply. Small models often put words or a code block around it.
fn answer_in<A: DeserializeOwned>(reply: &Reply) -> Result<A, String> {
    if reply.stop != StopReason::Finished {
        return Err("its answer is not complete".into());
    }
    let text = reply.text();
    let json = text
        .find('{')
        .zip(text.rfind('}'))
        .and_then(|(start, end)| text.get(start..=end))
        .ok_or("its answer holds no JSON")?;
    serde_json::from_str(json).map_err(|error| format!("its answer cannot be read: {error}"))
}
