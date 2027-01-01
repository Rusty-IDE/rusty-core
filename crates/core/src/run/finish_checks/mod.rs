//! The finish checks of the core. They only read facts, so they cost nothing.

mod cases_closed;
mod no_failed_check;
mod tasks_done;
mod tasks_not_dropped;
mod work_tested;
mod workflow_finished;

pub use cases_closed::CasesClosed;
pub use no_failed_check::NoFailedCheck;
pub use tasks_done::TasksDone;
pub use tasks_not_dropped::TasksNotDropped;
pub use work_tested::{PagesCanOpen, WorkTested, WORK_TESTED};
pub use workflow_finished::WorkflowFinished;
