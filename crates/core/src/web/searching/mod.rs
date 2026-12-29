//! Finding pages.
//!
//! `web_search.rs` is the tool. It asks the services in the order the app gave them. `search_service.rs` says what a service
//! must do, `with_key.rs` is what those with a key have in common, and each has a file of its own.

mod exa;
mod exa_without_key;
mod search_service;
mod tavily;
mod web_search;
mod with_key;

pub use exa::Exa;
pub use exa_without_key::ExaWithoutKey;
pub use search_service::{FoundPage, MaximumAge, SearchProblem, SearchService, WebQuery};
pub use tavily::Tavily;
pub(super) use web_search::WebSearch;
pub use with_key::WithKey;
