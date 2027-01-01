//! What [`workflows`](crate::workflows) shares.

mod open_workflow;
mod workflow;

/// The tool that ends a step. A run without it cannot work on a workflow.
pub const WORKFLOW_STEP: &str = "workflow_step";

/// The finish check that keeps a run from ending in the middle. Every run that works on a workflow has it.
pub const WORKFLOW_FINISHED: &str = "workflow_finished";

pub use open_workflow::{DoneStep, OpenWorkflow, PointId, StepEnd};
pub use workflow::{Proof, Workflow, WorkflowChoice, WorkflowStep};
