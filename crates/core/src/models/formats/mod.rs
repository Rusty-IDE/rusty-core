//! Translation code that several bridges share.
//!
//! A format has a folder: `request.rs` writes our input and `reply.rs` reads the answer. All formats share:
//! - `said.rs`: what each entry is for a model, and in which order it is read;
//! - `kept.rs`: hidden thinking that goes back to the model;
//! - `pieces.rs`: reading the pieces of an answer;
//! - `data_format.rs`: the choice between them, for a provider that uses more than one;
//! - `errors.rs`: what went wrong, because providers mix the errors of all formats.

pub mod chat_completions;
mod data_format;
mod errors;
mod kept;
pub mod messages;
mod pieces;
pub mod responses;
pub mod said;
#[cfg(test)]
pub mod tests;

pub use data_format::DataFormat;
pub use errors::{adjust, error};
pub use said::json_in_words;
