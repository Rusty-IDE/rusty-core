//! What a finish check found.

use serde::{Deserialize, Serialize};

use crate::protocol::{CheckName, Reason};

/// The result of one finish check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckReport {
    /// The check.
    pub check: CheckName,
    /// What it found.
    pub result: CheckResult,
}

/// What a finish check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckResult {
    /// This part is done.
    Passed,
    /// It is not. The model reads the text and continues.
    NotFinished {
        /// What is missing and what to do.
        text: String,
    },
    /// The check did not work. The user is told, not the model.
    CouldNotRun(Reason),
}
