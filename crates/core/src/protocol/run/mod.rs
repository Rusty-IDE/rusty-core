//! What [`run`](crate::run) shares: the pass, the events and the results of finish checks.

mod check;
mod event;
mod event_store;
mod run_pass;
mod run_settings;

pub use check::{CheckReport, CheckResult};
pub use event::{
    ApprovalSource, LiveEvent, RunEvent, RunOutcome, SavedEvent, Sequence, Update, WaitingFor,
    WorkTime,
};
pub use event_store::{EventStore, RunSummary, StoreError};
pub use run_pass::{McpRule, McpTools, Rejection, Ruling, RunPass, ToolRule};
pub use run_settings::{Limits, Mode, SecretPolicy};
