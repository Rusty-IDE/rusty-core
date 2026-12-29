//! Searching for code that fits a description.
//!
//! `search_codebase.rs` is the tool. `smart_search.rs` turns the description into patterns, with a small model when there
//! is one, and `ranking.rs` puts what they find in order.

mod ranking;
mod search_codebase;
mod smart_search;

pub use search_codebase::SearchCodebase;
