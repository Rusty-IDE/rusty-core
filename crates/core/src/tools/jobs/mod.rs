//! Work that goes on in the background while the agent does something else.
//!
//! `background_jobs.rs` starts, follows and stops the jobs of one run. `lasting_jobs.rs` keeps those that go on after their
//! run, and `started_job.rs` is one of either kind. `last_words.rs` keeps the end of what a job prints. What a job does, it does not know: [`JobWork`](crate::protocol::JobWork) comes from the tool that starts it.

mod background_jobs;
mod last_words;
mod lasting_jobs;
mod started_job;
#[cfg(test)]
mod tests;

pub use background_jobs::BackgroundJobs;
pub use lasting_jobs::{LastingJob, LastingJobs, Told};
