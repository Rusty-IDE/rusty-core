//! Asking models.
//!
//! # What it does
//! Gives the loop one way to use any model. Each integration has a [`Bridge`] for every data format it uses,
//! which translates between our data and the provider's; after it, nobody sees the provider's own data.
//!
//! # State it owns
//! For a few minutes, the list of models of each account.
//!
//! # Why it is built this way
//! Bridges do the hard work without any I/O, so they are tested completely with recorded replies. Sending,
//! signing in with a key, retrying and the secret scan are written once and wrap every model in the same way.
//!
//! # What we rejected
//! - Letting apps read a provider's own events. Each app would need its own provider code.
//! - One adapter over the old provider crates. They depend on the old runtime.
//!
//! # Known weaknesses
//! - Following every provider's changes is our job.
//! - Something only one provider offers needs a small trait of its own, as [`QuotaSource`] shows. With many of
//!   them, [`Integration`] would become wide.
//! - Recorded replies become old without the tests noticing. `integrations/codex/tests/real.rs` asks the real one.

mod catalog;
mod formats;
mod integration;
mod integrations;
mod quota;
mod rating;
mod sending;
mod signing_in;

pub use catalog::{Freshness, ModelCatalog};
pub use integration::{Integration, ModelList};
pub use integrations::*;
pub use quota::{Quota, QuotaLimit, QuotaSource};
pub use rating::Jev;
pub use sending::*;
pub use signing_in::*;
