//! Sending a request to a provider and reading its reply.
//!
//! `http_model.rs` puts the parts together: a bridge writes the request, `http.rs` sends it, the bridge's decoder makes
//! events of the answer, and `draft.rs` makes the reply of the events. `retrying.rs` and `shielded.rs` wrap any model.

mod bridge;
mod counted;
mod draft;
mod event_lines;
mod http;
mod http_model;
mod retrying;
mod secrets;
mod shielded;
#[cfg(test)]
mod tests;
mod transport;

pub use bridge::{
    Adjustments, Bridge, Ending, HiddenThinking, JsonForm, ReplyDecoder, SentPictures, ThinkingForm,
};
pub use counted::Counted;
pub use http::Http;
pub use http_model::HttpModel;
pub use retrying::{Patience, Retrying};
pub(crate) use secrets::hide as hide_secrets;
pub use shielded::Shielded;
pub use transport::{Transport, WireFailure, WireFrame, WireFrames, WireRequest};
