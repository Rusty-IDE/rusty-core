//! What a model receives, in one form for every provider.

use serde::{Deserialize, Serialize};

use crate::protocol::{ConversationId, Entry, PartName, Tokens, ToolSpec};

/// The complete input of one model call.
///
/// The order of the fields is the order the model reads them in. Nothing that changes during a run may
/// come before the history, because the provider's cache only covers an unchanged beginning.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelInput {
    /// The base prompt, then the skill.
    pub instructions: Vec<Section>,
    /// The tools, always in the same order.
    pub tools: Vec<ToolSpec>,
    /// The conversation. It only grows, except when it is compacted.
    pub history: Vec<HistoryItem>,
    /// Facts for this run, such as the open file. The model reads them after the latest message of the user, where they
    /// stay while the run goes on.
    pub changing: Vec<Section>,
    /// How to answer.
    pub settings: ReplySettings,
    /// What the provider's cache is filed under.
    pub cache_key: ConversationId,
    /// Who wants this reply. Some subscriptions count only what the user asked.
    pub asked_by: AskedBy,
}

/// Who wants a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskedBy {
    /// The user sent a message, and this is the first answer to it.
    User,
    /// The agent goes on by itself, or the core needs something such as a summary.
    Agent,
}

/// One item of the history a model reads.
#[derive(Debug, Clone, PartialEq)]
pub enum HistoryItem {
    /// An entry of the conversation.
    Entry(Entry),
    /// Stands for older entries that are left out.
    Summary(String),
}

/// A named piece of text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// Its name.
    pub name: PartName,
    /// What the model reads.
    pub text: String,
}

/// How the model should answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReplySettings {
    /// The longest reply, or the model's own limit.
    pub max_output: Option<Tokens>,
    /// How much to think, or the model's own choice. Comes from the `ModelRef` in use.
    pub effort: Option<Effort>,
    /// The form of the answer.
    pub format: ReplyFormat,
}

/// The form of an answer. A reply that calls tools is not an answer yet, so it does not apply to one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplyFormat {
    /// Free text.
    #[default]
    Text,
    /// JSON that fits a schema, such as for a workflow step. The gatekeeper refuses it for a model that cannot do it.
    Json {
        /// The name of the form.
        name: String,
        /// The JSON schema.
        schema: serde_json::Value,
    },
}

/// How much a model should think before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Effort {
    /// As little as possible.
    Low,
    /// Some.
    Medium,
    /// A lot.
    High,
    /// More than a lot.
    ExtraHigh,
    /// As much as the model can.
    Max,
}

impl Effort {
    /// Its name with every provider.
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "xhigh",
            Self::Max => "max",
        }
    }

    /// The effort with this name. `None` for one we do not offer, such as "ultra".
    pub fn named(name: &str) -> Option<Self> {
        let all = [
            Self::Low,
            Self::Medium,
            Self::High,
            Self::ExtraHigh,
            Self::Max,
        ];
        all.into_iter().find(|effort| effort.name() == name)
    }
}
