//! Work that goes on in the background while the agent does something else.
//!
//! `background_jobs.rs` starts, follows and stops the jobs of one run. `last_words.rs` keeps the end of what a job
//! prints. What a job does, it does not know: [`JobWork`](crate::protocol::JobWork) comes from the tool that starts it.

mod background_jobs;
mod last_words;
#[cfg(test)]
mod tests;

pub use background_jobs::BackgroundJobs;
