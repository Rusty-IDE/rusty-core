//! Keeps the user's secrets out of searches and addresses.

use crate::{
    models::hide_secrets,
    protocol::{ToolOutcome, ToolProblem},
};

/// Refuses a text that holds a key or a password. It would leave the computer, and stay in the records of others.
pub(super) fn no_secrets(text: &str) -> Result<(), ToolOutcome> {
    match hide_secrets(text) {
        None => Ok(()),
        Some(hidden) => Err(ToolOutcome::Failed {
            problem: ToolProblem::Refused,
            text: format!(
                "This would send a key or password to the web, so nothing was sent: {hidden}. Leave it out."
            ),
            facts: Vec::new(),
        }),
    }
}
