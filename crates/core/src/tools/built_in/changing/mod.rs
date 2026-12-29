//! Changing files: all changes of a call or none.
//!
//! `apply_changes.rs` is the tool. `drafts.rs` works out the new texts before anything is written, and `replace_text.rs`
//! replaces a piece of one text.

mod apply_changes;
mod drafts;
mod replace_text;

pub use apply_changes::ApplyChanges;
