//! Why something was decided.

use serde::{Deserialize, Serialize};

/// Why something was decided, in words a person can read. Never compare it to make a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason(pub String);

impl Reason {
    /// A reason with this text.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}
