//! What [`models`](crate::models) shares: a model, what it is asked and what it replies.

mod decider;
mod model;
mod model_choice;
mod model_input;
mod reply;
mod work_rater;

pub use decider::{Decider, Decision, NotDecided, PossibleWay, ToDecide};
pub use model::{Abilities, Detail, FoundModel, Model, ModelError, ModelInfo};
pub use model_choice::{LevelModels, ModelChoice, ModelRef};
pub use model_input::{
    AskedBy, Effort, HistoryItem, ModelInput, ReplyFormat, ReplySettings, Section,
};
pub use reply::{
    ProviderData, Reply, ReplyEvent, ReplyPart, StopReason, ToolArguments, ToolCallRequest,
};
pub use work_rater::{AutoChoice, Level, ModelPick, NotRated, Rating, WorkRater, WorkToRate};
