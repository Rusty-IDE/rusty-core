//! Shortens a conversation that no longer fits the model.
//!
//! Nothing is deleted. A [`Compaction`] only says how the saved entries are shown to the model.
//!
//! `new_milestone` does it when a milestone of a plan ends, also when there is room, because what was read for the last one only
//! distracts. `shorten` tries the cheapest way first: old copies of files, then a summary, then cutting long tool output.

mod new_milestone;
mod shorten;
mod summarise;

pub(super) use new_milestone::new_milestone;
pub(super) use shorten::{shorten, Limits, Shortened};

use serde::{Deserialize, Serialize};

use crate::protocol::EntryNumber;

/// How a conversation is shown after it was shortened. Pinned entries are not affected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compaction {
    /// The last entry when it was made. Later entries are shown in full. Up to here, old copies of files are left out.
    pub at: EntryNumber,
    /// What stands for the older entries, if anything does.
    pub summary: Option<Summary>,
    /// The most characters shown of each tool result, if there is a limit.
    pub longest_output: Option<usize>,
}

/// Stands for older entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// The last entry it stands for.
    pub up_to: EntryNumber,
    /// What the model reads.
    pub text: String,
}
