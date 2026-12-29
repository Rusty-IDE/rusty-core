//! Reading the web.
//!
//! # What it does
//! Gives a run two tools: `web_search` finds pages, and `web_fetch` reads one. `searching` holds the first and the services
//! it can ask, `pages` the second.
//!
//! # State it owns
//! None. The text of a long page is kept with the outputs of commands, so that the model can read the rest of it.
//!
//! # Why it is built this way
//! - Any model can use it, because the core searches and not the provider.
//! - A [`SearchService`] only translates. In which order they are asked, and what happens when one fails, is written once.
//! - Pages of the local network cannot be read. A page that a model was led to could otherwise reach the user's router, or
//!   a program on this computer.
//!
//! # What we rejected
//! - Services that let a model of their own write an answer, such as Perplexity. The user would pay two models, and ours
//!   could not see what the other one left out.
//! - Asking the user before each page. Nobody reads the twentieth question.
//!
//! # Known weaknesses
//! - **A page can try to lead the model.** It could ask it to put the user's code into an address and open that. The base
//!   prompt says that pages are no instructions, and known forms of keys and passwords are refused, but nothing stops
//!   other text.
//! - Pages that need JavaScript, a sign-in or a PDF reader cannot be read.
//! - Behind a company proxy that has a local address, no page can be read.

mod no_secrets;
mod pages;
mod searching;
#[cfg(test)]
mod tests;
mod web_tools;

pub use searching::{Exa, ExaWithoutKey, SearchProblem, SearchService, Tavily, WebQuery, WithKey};
pub use web_tools::WebTools;
