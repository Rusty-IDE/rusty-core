//! What `cargo` prints.

use std::{collections::BTreeMap, sync::LazyLock};

use regex::{Regex, RegexSet};

use crate::tools::built_in::patterns::{any_of, pattern};

/// How many warnings are shown whole. The others are counted.
const WARNINGS: usize = 15;

/// A line for each crate, such as `   Compiling serde v1.0.0`.
static CRATE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s+(Checking|Compiling|Documenting|Downloaded|Fresh) \S+ v\d"));

/// Lines that only say that cargo is busy.
static BUSY: LazyLock<RegexSet> = LazyLock::new(|| {
    any_of(&[
        r"^\s+(Adding|Archiving|Fetching|Locking|Packaging|Removing|Unpacking|Updating|Verifying) ",
        r"^\s+(Blocking waiting for file lock|Downloading crates)",
    ])
});

/// The first line of a warning about the code. Not the line that counts them, `warning: x (lib) generated 3 warnings`.
static WARNING: LazyLock<Regex> = LazyLock::new(|| pattern(r"^warning(\[\w+\])?: (?<message>.+)$"));
static COUNTS_WARNINGS: LazyLock<Regex> = LazyLock::new(|| pattern(r"generated \d+ warnings?"));

/// Counts crates and leaves out progress. Keeps every error, and the first warnings.
pub(super) fn shorten(output: &str) -> String {
    first_warnings(&crates_counted(output)).join("\n")
}

/// The lines without progress, where each kind of crate line is one line with their number.
fn crates_counted(output: &str) -> Vec<String> {
    let kind = |line: &str| CRATE.captures(line).map(|found| found[1].to_owned());
    let mut counts = BTreeMap::<_, usize>::new();
    for kind in output.lines().filter_map(kind) {
        *counts.entry(kind).or_default() += 1;
    }
    let lines = output.lines().filter(|line| !BUSY.is_match(line));
    lines
        .filter_map(|line| match kind(line) {
            None => Some(line.into()),
            // Only the first line of a kind still finds its number.
            Some(kind) => {
                let count = counts.remove(&kind)?;
                Some(format!("   {kind} [{count} times]"))
            }
        })
        .collect()
}

/// The lines without the warnings after the first ones.
fn first_warnings(lines: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut shown = 0;
    let mut left_out = BTreeMap::<&str, usize>::new();
    for message in lines.chunk_by(|line, next| !line.trim().is_empty() && !starts_message(next)) {
        match message.first().and_then(|line| warning(line)) {
            Some(warning) if shown == WARNINGS => *left_out.entry(warning).or_default() += 1,
            Some(_) => {
                shown += 1;
                kept.extend_from_slice(message);
            }
            None => kept.extend_from_slice(message),
        }
    }
    let more = left_out
        .iter()
        .map(|(warning, count)| format!("[{count} more: warning: {warning}]"));
    kept.extend(more);
    kept
}

/// A message goes on until an empty line or the next message.
fn starts_message(line: &str) -> bool {
    line.starts_with("error") || line.starts_with("warning")
}

/// What a warning says, when this is the first line of one.
fn warning(line: &str) -> Option<&str> {
    let message = WARNING.captures(line)?.name("message")?.as_str();
    (!COUNTS_WARNINGS.is_match(message)).then_some(message)
}
