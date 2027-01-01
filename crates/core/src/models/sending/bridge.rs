//! Translates between our data and a provider's.

use crate::models::{WireFailure, WireFrame, WireRequest};
use crate::protocol::{
    ModelError, ModelInfo, ModelInput, ProviderData, ReplyEvent, StopReason, Tokens,
};

/// Speaks a provider's language. Does no I/O.
///
/// Every implementation must:
/// - refuse input it cannot express, instead of leaving it out;
/// - send `ProviderData` back only when it belongs to its own integration;
/// - decide nothing about permissions, retries or the repair of tool calls.
///
/// Implementations: one for each data format an integration uses. Copilot has three, because its models use
/// different ones. Bridges may share code from `formats`.
pub trait Bridge: Send + Sync {
    /// Our input as the provider's request, with everything learned from earlier refusals.
    fn request(
        &self,
        input: &ModelInput,
        info: &ModelInfo,
        adjustments: &Adjustments,
    ) -> Result<WireRequest, ModelError>;

    /// What to change when the provider refused a request only because of a setting. `None` when that is not the
    /// problem, or when the change was made already, so the same problem is never corrected twice.
    fn adjust(&self, failure: &WireFailure, adjustments: &Adjustments) -> Option<Adjustments>;

    /// A decoder for one reply.
    fn decoder(&self, info: &ModelInfo) -> Box<dyn ReplyDecoder>;

    /// A failed request in our terms.
    fn error(&self, failure: &WireFailure) -> ModelError;
}

/// Changes to the settings of a request that a provider asked for by refusing one.
///
/// They only concern settings. What the model reads is never changed here, except its own hidden thinking and pictures. It is
/// told when a picture is missing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Adjustments {
    /// The longest reply the provider really accepts.
    pub max_output: Option<Tokens>,
    /// How to ask for thinking.
    pub thinking: ThinkingForm,
    /// Whether to send back the hidden thinking of earlier replies.
    pub hidden_thinking: HiddenThinking,
    /// How to ask for an answer in JSON.
    pub json: JsonForm,
    /// Which pictures are sent.
    pub pictures: SentPictures,
}

/// Which pictures go to a model that can see. Some providers take fewer than we send, and lists of models can be wrong.
/// The chat must still go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SentPictures {
    /// All of them.
    #[default]
    Send,
    /// Only the newest, because that was refused.
    OnlyNewest,
    /// None, because that was refused as well.
    LeaveOut,
}

/// How a request asks for an answer in JSON. Anthropic's setting refuses many ordinary schemas, such as one with a
/// smallest number, and some providers do not know theirs for every model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JsonForm {
    /// With the setting of the provider, which makes sure that the answer fits.
    #[default]
    Setting,
    /// In the instructions. The model usually obeys, but nothing makes sure of it.
    InWords,
}

/// Which hidden thinking of earlier replies goes back to the provider. It is refused when the user changed the account
/// since, and by some models when anything before it changed. The chat must still go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HiddenThinking {
    /// All of it.
    #[default]
    Send,
    /// Only what the model thought since the latest message of the user. What was before it may have changed.
    SinceRequest,
    /// None, because that was refused as well.
    LeaveOut,
}

/// How a request asks for thinking. Newer models refuse the older form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThinkingForm {
    /// The form the bridge expects this model to accept.
    #[default]
    Expected,
    /// The other one, because the first was refused.
    Other,
}

/// Turns one of the provider's replies into ours, piece by piece.
///
/// It gives only events. The reply is made from them in one place, `draft.rs`, the same for every provider.
///
/// Every implementation must:
/// - give each tool call one id that is unique in the conversation, also when the provider gives none;
/// - make each tool call ready exactly once;
/// - mark broken arguments as broken;
/// - report usage as the total so far, and an unknown number as unknown;
/// - return an error from `finish` when the reply is not complete.
pub trait ReplyDecoder: Send {
    /// Reads the next piece. It may hold no event, or several.
    fn feed(&mut self, frame: &WireFrame) -> Result<Vec<ReplyEvent>, ModelError>;

    /// How the reply ended, after the last piece.
    fn finish(self: Box<Self>) -> Result<Ending, ModelError>;
}

/// How a complete reply ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Ending {
    /// Why the model stopped.
    pub stop: StopReason,
    /// Data the provider wants back with the next request.
    pub keep: Option<ProviderData>,
}
