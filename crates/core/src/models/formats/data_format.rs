//! Which data format a model uses.

use serde_json::Value;

use super::{
    chat_completions,
    messages::{self, ClaudeThinking},
    responses,
};
use crate::{
    models::{Adjustments, ReplyDecoder},
    protocol::{IntegrationName, ModelError, ModelInfo, ModelInput},
};

/// A data format. A list of models saves its name in [`ModelInfo::route`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFormat {
    /// The one of Anthropic, with how the model is asked to think.
    Messages(ClaudeThinking),
    /// The newer one of OpenAI.
    Responses,
    /// The older one of OpenAI, which most providers copied.
    ChatCompletions,
}

const ALL: [DataFormat; 4] = [
    DataFormat::Messages(ClaudeThinking::Adaptive),
    DataFormat::Messages(ClaudeThinking::Budget),
    DataFormat::Responses,
    DataFormat::ChatCompletions,
];

impl DataFormat {
    /// The name in [`ModelInfo::route`].
    pub fn name(self) -> &'static str {
        match self {
            Self::Messages(ClaudeThinking::Adaptive) => "messages",
            Self::Messages(ClaudeThinking::Budget) => "messages with a thinking budget",
            Self::Responses => "responses",
            Self::ChatCompletions => "chat completions",
        }
    }

    /// The format that was saved with a model.
    pub fn saved(info: &ModelInfo) -> Option<Self> {
        let route = info.route.as_deref();
        ALL.into_iter().find(|format| Some(format.name()) == route)
    }

    /// Our input in this format.
    pub fn body(
        self,
        input: &ModelInput,
        info: &ModelInfo,
        adjustments: &Adjustments,
        integration: &IntegrationName,
    ) -> Result<Value, ModelError> {
        match self {
            Self::Messages(thinking) => {
                messages::body(input, info, adjustments, integration, thinking)
            }
            Self::Responses => responses::body(input, info, adjustments, integration),
            Self::ChatCompletions => chat_completions::body(input, info, adjustments, integration),
        }
    }

    /// Reads one answer in this format.
    pub fn decoder(self, integration: &IntegrationName, info: &ModelInfo) -> Box<dyn ReplyDecoder> {
        match self {
            Self::Messages(_) => Box::new(messages::MessagesDecoder::new(integration, info)),
            Self::Responses => Box::new(responses::ResponsesDecoder::new(integration, info)),
            Self::ChatCompletions => {
                Box::new(chat_completions::ChatDecoder::new(integration, info))
            }
        }
    }
}
