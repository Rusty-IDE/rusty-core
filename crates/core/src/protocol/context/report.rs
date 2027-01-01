//! Reports about how the model's input was made.

use serde::{Deserialize, Serialize};

use crate::protocol::{PartName, Reason, Tokens, Usage};

/// Where a text or skill comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Shipped with the core.
    BuiltIn,
    /// The user's own.
    User,
    /// Part of the project, so possibly written by someone else.
    Project,
    /// Made by the core while running.
    Run,
}

/// How one model input was built. Answers "what did the model see, and why?".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildReport {
    /// Every part, in the order the model reads them, including those left out.
    pub parts: Vec<PartReport>,
    /// The size of the whole input: what the provider last counted, and an estimate of what was added since. The sizes
    /// of the parts are all estimates, so their sum can be different.
    pub total: Tokens,
    /// How much the model accepts at once. 0 in runs from before this was saved.
    #[serde(default)]
    pub window: Tokens,
    /// The parts that differ from the previous input. A change before the history breaks the cache.
    pub changed: Vec<PartName>,
}

/// What happened to one part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartReport {
    /// The part.
    pub name: PartName,
    /// Where its text comes from. `User` for a personal edit.
    pub origin: Origin,
    /// Its size.
    pub size: Tokens,
    /// Whether the model saw it.
    pub outcome: PartOutcome,
}

/// Whether the model saw a part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartOutcome {
    /// All of it.
    Included,
    /// Some of it.
    Shortened(Reason),
    /// None of it.
    LeftOut(Reason),
}

/// How the conversation was shortened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionReport {
    /// Its size before.
    pub before: Tokens,
    /// Its size afterwards.
    pub after: Tokens,
    /// How many entries the model no longer sees in full.
    pub entries: usize,
    /// How many older entries it still sees in full, because they matter.
    pub kept: usize,
    /// What the shortening used. Counts towards the run.
    pub usage: Usage,
    /// How it was done.
    pub method: CompactionMethod,
}

/// A way to shorten a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompactionMethod {
    /// Copies of files that were read again later were left out. Nothing is lost.
    OldCopies,
    /// A model wrote a summary of the older entries.
    Summary,
    /// The older entries were left out, because no summary could be written. The task list and the names of files stay.
    LeftOut,
    /// The next milestone of a plan began. The plan and the reports about the earlier ones stay.
    NewMilestone,
}
