//! What the model says when it reports a step.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

/// What to do with the current step.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepArguments {
    /// The number of the current step.
    pub step: usize,
    /// What to do with it.
    pub action: StepAction,
    /// For `done`, what you did and how you know that it is right. For `skip`, why the step is not needed. For `wait`, your
    /// question. The user reads it.
    pub text: String,
    /// Values that became known in this step, by their names, such as the new version. Only for `done`.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

/// What can be done with a step.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepAction {
    /// It is done.
    Done,
    /// It is not needed this time. The user has to agree.
    Skip,
    /// Only the user can help. The step stays open.
    Wait,
}
