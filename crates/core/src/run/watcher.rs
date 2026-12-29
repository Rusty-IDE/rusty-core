//! Notices an agent that goes in circles.

use std::sync::LazyLock;

use regex::Regex;

use crate::protocol::{Fact, ToolArguments, ToolCallRequest, ToolOutcome};

/// After so many failed calls in a row, the agent gets advice.
const FAILED_IN_A_ROW: u32 = 4;

/// After so many same results in a row, the agent gets advice. After as many again, the run stops.
const SAME_RESULTS: u32 = 3;

/// What differs between two results that say the same: the number of a kept output, its size, and how long it took.
static CHANCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"read_output \d+|shortened from \d+ to \d+|\d+(\.\d+)?\s?m?s\b")
        .unwrap_or_else(|error| unreachable!("{error}"))
});

/// Watches the tool calls of one run.
///
/// Both numbers are from the old core, where 45 of 1,631 sessions reached one of them. Many reads or changes of one file
/// are not counted, because good runs have as many.
///
/// Known weaknesses: it does not notice a loop of two calls in turn, or one with a small difference in each call.
#[derive(Debug, Clone, Default)]
pub(super) struct Watcher {
    failed: u32,
    last: Option<Seen>,
    /// How many times in a row the last call had this result.
    same: u32,
    /// How many times it was when the agent got advice about it.
    advised_at: Option<u32>,
}

/// A call and its result.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    tool: String,
    arguments: ToolArguments,
    result: String,
}

/// What to do about an agent that goes in circles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Circling {
    /// Tell it.
    Advise {
        /// What the agent reads.
        advice: &'static str,
        /// What the user reads.
        why: String,
    },
    /// End the run, for this reason.
    Stop(String),
}

impl Watcher {
    /// Notes a call that ended or was refused.
    pub fn saw(&mut self, call: &ToolCallRequest, outcome: &ToolOutcome) {
        self.failed = if is_failure(outcome) {
            self.failed + 1
        } else {
            0
        };
        let seen = Seen {
            tool: call.name.clone(),
            arguments: call.arguments.clone(),
            result: CHANCE.replace_all(text_of(outcome), "").into_owned(),
        };
        if self.last.as_ref() == Some(&seen) {
            self.same += 1;
        } else {
            self.last = Some(seen);
            self.same = 1;
            self.advised_at = None;
        }
    }

    /// What to do now. Asked when all calls of a reply have ended, so that the agent can read the advice before it counts
    /// against it.
    pub fn circling(&mut self) -> Option<Circling> {
        let tool = self.last.as_ref().map(|seen| seen.tool.as_str())?;
        if let Some(advised) = self.advised_at {
            return (self.same >= advised + SAME_RESULTS).then(|| {
                Circling::Stop(format!(
                    "the agent called {tool} {} times in a row with the same result",
                    self.same
                ))
            });
        }
        if self.same >= SAME_RESULTS {
            self.advised_at = Some(self.same);
            return Some(Circling::Advise {
                advice: SAME_AGAIN,
                why: format!(
                    "The agent repeats the same {tool} call, so it was told to try something else."
                ),
            });
        }
        if self.failed >= FAILED_IN_A_ROW {
            let why = format!(
                "{} calls in a row failed, so the agent was told to look for the cause.",
                self.failed
            );
            // Counted anew, so that this advice gets time to help.
            self.failed = 0;
            return Some(Circling::Advise {
                advice: ALL_FAILED,
                why,
            });
        }
        None
    }
}

const SAME_AGAIN: &str =
    "You made the same call several times, with the same result each time. Another time will not change it, and the run \
     is stopped if you go on like this. Use what the result says, or try another way. If you wait for something, start a \
     command in the background that ends when it is there. If nothing is left to try, say in your answer what is \
     missing.";

const ALL_FAILED: &str =
    "Your last calls all failed. Stop and read the errors again: what do they have in common? Check what you take for \
     granted, such as a path, a name or the folder, before the next try. If this way cannot work, take another one.";

/// A check that ran and failed is a result, and no failed call.
fn is_failure(outcome: &ToolOutcome) -> bool {
    let is_result = |fact: &Fact| matches!(fact, Fact::CheckRan { .. });
    matches!(outcome, ToolOutcome::Failed { facts, .. } if !facts.iter().any(is_result))
}

fn text_of(outcome: &ToolOutcome) -> &str {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => "",
    }
}
