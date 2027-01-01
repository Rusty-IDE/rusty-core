//! What one provider does differently.

use serde_json::Value;

use crate::{
    models::{
        formats::{json_in_words, DataFormat},
        KeyPlace,
    },
    protocol::{Abilities, CredentialName, Effort, ModelInfo, ModelInput, ModelName, Tokens},
};

/// Careful guesses for a model that does not tell.
const WINDOW: u64 = 128_000;
const LONGEST_REPLY: u64 = 16_000;

/// The efforts that every model with efforts knows.
pub const USUAL_EFFORTS: [Effort; 3] = [Effort::Low, Effort::Medium, Effort::High];

/// One provider with a key. Everything that is not here is the same for all of them.
///
/// Implementations: one file per provider, in this folder.
pub trait Service: Send + Sync {
    /// Its address with the version, without a slash at the end.
    fn address(&self) -> &str;

    /// The format that the list of models belongs to.
    fn list_format(&self) -> DataFormat {
        DataFormat::ChatCompletions
    }

    /// Where the key goes. Anthropic's format has a place of its own, and OpenCode refuses any other there.
    fn key_place(&self, format: DataFormat) -> KeyPlace {
        match format {
            DataFormat::Messages(_) => KeyPlace::Header("x-api-key".into()),
            DataFormat::Responses | DataFormat::ChatCompletions => KeyPlace::Bearer,
        }
    }

    /// Headers for every request, with the names of the credentials that hold their values.
    fn secret_headers(&self) -> &[(String, CredentialName)] {
        &[]
    }

    /// Whether it can take long until an answer starts.
    fn starts_slowly(&self) -> bool {
        false
    }

    /// Where the list of models is.
    fn list_path(&self) -> &str {
        "/models"
    }

    /// Reads a model of the list. `None` for one that cannot chat, or that speaks a format we do not have.
    ///
    /// Also used for a model that is not on the list. The entry then holds nothing but the `id`.
    fn read(&self, entry: &Value) -> Option<ModelInfo>;

    /// Whether a reply says what it cost.
    fn tells_cost(&self) -> bool {
        false
    }

    /// Headers that only this provider wants when a model is asked.
    fn headers(&self, _input: &ModelInput) -> Vec<(String, String)> {
        vec![]
    }

    /// Changes the body where this provider wants something else than the format says.
    fn adapt(&self, _body: &mut Value, _input: &ModelInput) {}
}

/// A model of which only the name is known.
pub fn careful(name: &str) -> ModelInfo {
    ModelInfo {
        name: ModelName(name.into()),
        label: name.into(),
        context_window: Tokens(WINDOW),
        max_output: Tokens(LONGEST_REPLY),
        can: Abilities {
            use_tools: true,
            use_several_tools: true,
            // Asking a model to think that cannot is refused.
            think: false,
            answer_in_json: true,
            // Found out from the list. A picture that is refused is taken back, see `SentPictures`.
            see_pictures: false,
            run_own_tools: false,
        },
        efforts: vec![],
        route: Some(DataFormat::ChatCompletions.name().into()),
    }
}

/// The start of every `read`: the name, and the limits that are told.
pub fn listed(entry: &Value, label: &Value, window: &Value, longest: &Value) -> ModelInfo {
    let mut info = careful(entry["id"].as_str().unwrap_or_default());
    if let Some(label) = label.as_str() {
        info.label = label.into();
    }
    let window = window.as_u64().filter(|window| *window > 0);
    let longest = longest.as_u64().filter(|longest| *longest > 0);
    info.context_window = Tokens(window.unwrap_or(WINDOW));
    // Some say that a reply can fill the whole window. No room would be left for the conversation.
    let most = info.context_window.0 / 2;
    info.max_output = Tokens(longest.unwrap_or(LONGEST_REPLY).min(most));
    info
}

/// The efforts we know of a list of names.
pub fn efforts(names: &Value) -> Vec<Effort> {
    let names = names.as_array().into_iter().flatten();
    let names = names.filter_map(Value::as_str);
    names.filter_map(Effort::named).collect()
}

/// Moves a wanted schema from the setting into the instructions, for a model that refuses the setting. Tells whether there was
/// one.
pub fn schema_in_words(body: &mut Value) -> bool {
    let format = body.as_object_mut();
    let Some(format) = format.and_then(|body| body.remove("response_format")) else {
        return false;
    };
    let words = json_in_words(&format["json_schema"]["schema"]);
    let instructions = &mut body["messages"][0]["content"];
    let before = instructions.as_str().unwrap_or_default();
    *instructions = format!("{before}\n\n{words}").into();
    true
}

/// Whether a list contains this name.
pub fn has(list: &Value, name: &str) -> bool {
    let list = list.as_array().into_iter().flatten();
    list.into_iter().any(|entry| entry == name)
}
