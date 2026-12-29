//! A small model that gives one answer.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;

use crate::protocol::{
    Abilities, Entry, HistoryItem, LiveEvent, MessagePart, Model, ModelError, ModelInfo,
    ModelInput, ModelName, Reply, ReplyFormat, ReplyPart, RunScope, StopReason, Tokens, Usage,
};

/// Always answers the same and remembers what it was asked.
pub struct FakeModel {
    info: ModelInfo,
    answer: Result<Reply, ModelError>,
    asked: Mutex<Vec<ModelInput>>,
}

/// A model that says this.
pub fn says(text: &str) -> Arc<FakeModel> {
    ends_with(text, StopReason::Finished)
}

/// A model whose reply ends for this reason.
pub fn ends_with(text: &str, stop: StopReason) -> Arc<FakeModel> {
    answers(Ok(Reply {
        parts: vec![
            ReplyPart::Thinking("{not this}".into()),
            ReplyPart::Text(text.into()),
        ],
        stop,
        usage: Usage::default(),
        keep: None,
    }))
}

/// A model that cannot be reached.
pub fn fails() -> Arc<FakeModel> {
    answers(Err(ModelError::RateLimited { retry_after: None }))
}

fn answers(answer: Result<Reply, ModelError>) -> Arc<FakeModel> {
    let info = ModelInfo {
        name: ModelName("small".into()),
        label: "Small".into(),
        context_window: Tokens(100_000),
        max_output: Tokens(8_000),
        can: Abilities {
            answer_in_json: true,
            ..Abilities::default()
        },
        efforts: Vec::new(),
        route: None,
    };
    Arc::new(FakeModel {
        info,
        answer,
        asked: Mutex::default(),
    })
}

impl FakeModel {
    /// Every input so far.
    pub fn inputs(&self) -> Vec<ModelInput> {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clone()
    }

    /// Every question so far.
    pub fn questions(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.iter().map(question).collect()
    }

    /// Whether it was asked for JSON.
    pub fn was_asked_for_json(&self) -> bool {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let is_json =
            |input: &ModelInput| matches!(input.settings.format, ReplyFormat::Json { .. });
        asked.iter().all(is_json)
    }
}

fn question(input: &ModelInput) -> String {
    match &input.history[..] {
        [HistoryItem::Entry(Entry::User(message))] => {
            let MessagePart::Text(text) = &message.parts[0];
            text.clone()
        }
        other => panic!("one message was expected: {other:?}"),
    }
}

#[async_trait]
impl Model for FakeModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(input.clone());
        scope
            .live
            .send(LiveEvent::Reply(crate::protocol::ReplyEvent::Text(
                "shown".into(),
            )));
        self.answer.clone()
    }
}
