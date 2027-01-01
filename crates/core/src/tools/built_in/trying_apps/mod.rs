//! Starting an app and trying it.
//!
//! `run_app.rs` is the tool. `apps.rs` starts the apps, as background jobs, and knows which still run. `requests.rs` sends
//! them HTTP requests. Without this tool a model needs five calls for the same: start, wait, `curl`, look for errors, stop.
//!
//! Nobody is asked about a request, because it only reaches an app that the user has allowed to start: its port had to be free
//! before.
//!
//! Known weaknesses: an app that takes another port than it was told is only found when the model reads that. There is no HTTPS.
//! Pages are for `trying_pages`, which opens those of an app that runs here.

mod apps;
mod requests;
mod run_app;
#[cfg(test)]
mod tests;

pub use apps::Apps;
pub use run_app::RunApp;
