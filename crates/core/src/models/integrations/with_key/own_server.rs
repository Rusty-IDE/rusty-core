//! A server of the user: a local one such as Ollama, LM Studio, vLLM or llama.cpp, or an address of a company.
//!
//! Known weakness: most local servers do not tell how much their models can read. Without [`OwnServer::window`] it is a
//! guess, and a server that has less may cut the start of the conversation without telling. Few tell that a model sees
//! pictures, and then none are sent.

use serde_json::{json, Value};

use super::service::{has, listed, Service};
use crate::{
    models::{
        formats::{messages::ClaudeThinking, DataFormat},
        KeyPlace,
    },
    protocol::{CredentialName, Effort, ModelInfo, Tokens},
};

/// Smaller than for others, because the memory of the computer limits it.
const WINDOW: u64 = 32_000;

/// A server, and what the user or the app knows about the model that is asked there.
#[derive(Debug, Clone)]
pub struct OwnServer {
    /// Its address with the version, such as `http://localhost:11434/v1`.
    pub address: String,
    /// What it speaks.
    pub format: ServerFormat,
    /// Where it expects the key.
    pub key: KeyPlace,
    /// Headers it wants with every request, and the names of the credentials with their values. All of them are treated as
    /// secret, because nobody can tell which ones are.
    pub headers: Vec<(String, CredentialName)>,
    /// How much the model can read, when the user wrote it down. It counts more than what the server says.
    pub window: Option<Tokens>,
    /// The same as a list of known models says. It counts less than what the server says.
    pub usual_window: Option<Tokens>,
    /// How long a reply can be.
    pub longest_reply: Option<Tokens>,
    /// How much the model can be asked to think. Without any it is not asked, because many servers refuse a setting they do
    /// not know. Thinking is still shown.
    pub efforts: Vec<Effort>,
}

/// The data format of a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerFormat {
    /// The older one of OpenAI, which most servers copied.
    ChatCompletions,
    /// The newer one of OpenAI.
    Responses,
    /// The one of Anthropic.
    Messages,
}

impl OwnServer {
    fn format(&self) -> DataFormat {
        match self.format {
            ServerFormat::ChatCompletions => DataFormat::ChatCompletions,
            ServerFormat::Responses => DataFormat::Responses,
            ServerFormat::Messages => DataFormat::Messages(ClaudeThinking::Adaptive),
        }
    }
}

impl Service for OwnServer {
    fn address(&self) -> &str {
        self.address.trim().trim_end_matches('/')
    }

    fn list_format(&self) -> DataFormat {
        self.format()
    }

    fn key_place(&self, _format: DataFormat) -> KeyPlace {
        self.key.clone()
    }

    fn secret_headers(&self) -> &[(String, CredentialName)] {
        &self.headers
    }

    /// It may load the model first.
    fn starts_slowly(&self) -> bool {
        true
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        let names = [
            "max_model_len",
            "context_length",
            "context_window",
            "max_input_tokens",
        ];
        let told = names.iter().find_map(|name| entry[*name].as_u64());
        let tokens = |tokens: Option<Tokens>| tokens.map(|tokens| tokens.0);
        let window = tokens(self.window).or(told).or(tokens(self.usual_window));
        let window = json!(window.unwrap_or(WINDOW));
        let longest = json!(tokens(self.longest_reply));
        let mut info = listed(entry, &entry["name"], &window, &longest);
        info.can.see_pictures = has(&entry["input_modalities"], "image")
            || has(&entry["architecture"]["input_modalities"], "image")
            || has(&entry["capabilities"], "vision");
        info.can.think = !self.efforts.is_empty();
        info.efforts.clone_from(&self.efforts);
        info.route = Some(self.format().name().into());
        Some(info)
    }
}
