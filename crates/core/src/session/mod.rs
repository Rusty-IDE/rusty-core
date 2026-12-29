//! Keeps runs from getting in each other's way.
//!
//! # What it does
//! Leases a conversation to one run, knows which runs work now, closes runs that broke off, remembers what the user
//! allowed, and deletes chats. The front door starts runs with it.
//!
//! # State it owns
//! The leases, the list of active runs, and what the user allowed for each chat until the app closes. Nothing else is
//! kept after a run ends.
//!
//! # Why it is built this way
//! A run loads what it needs and saves as it goes, so many can work at once and none depends on what is
//! left in memory. The pass is saved before the run starts, so no run exists without its rules.
//!
//! # What we rejected
//! Sending the pass as a broadcast event. A listener could miss it, or two could start the run.
//!
//! # Known weaknesses
//! - After a crash a conversation stays blocked for up to 30 seconds.
//! - A run is not continued after a crash. The next message starts a new one on the same history.

mod active_runs;
mod after_crash;
mod chat_remover;
mod kept_lease;
mod lease_store;
mod remembering_approver;
#[cfg(test)]
mod tests;

pub use active_runs::{ActiveRuns, RunControls};
pub use after_crash::close_broken_runs;
pub use chat_remover::{ChatRemover, DeleteError};
pub use kept_lease::KeptLease;
pub use lease_store::{Lease, LeaseError, LeaseStore, LEASE_TIME, RENEW_EVERY};
pub use remembering_approver::RememberingApprover;
