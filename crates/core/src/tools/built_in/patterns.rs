//! The regular expressions that are written in this folder.

use regex::{Regex, RegexSet};

/// A pattern that is written in this folder.
#[expect(
    clippy::expect_used,
    reason = "the pattern is ours, and the tests use every one"
)]
pub(super) fn pattern(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern in the source is correct")
}

/// Several of them, to see whether any fits.
#[expect(
    clippy::expect_used,
    reason = "the patterns are ours, and the tests use every one"
)]
pub(super) fn any_of(patterns: &[&str]) -> RegexSet {
    RegexSet::new(patterns).expect("a pattern in the source is correct")
}
