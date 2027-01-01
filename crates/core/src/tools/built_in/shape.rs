//! Recognises texts that say the same with other numbers.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::patterns::pattern;

/// Ids, addresses and numbers.
static CHANGING: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?i)\b0x[0-9a-f]+\b",
        r"|\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b",
        r"|\b[0-9a-f]{8,}\b",
        r"|\d+(?:[.:,]\d+)*",
    ))
});

/// The text with a sign in the place of every number and id. Two texts with the same shape mean the same problem.
pub(super) fn shape(text: &str) -> String {
    let sign = |found: &Captures<'_>| {
        let is_word = found[0].chars().all(char::is_alphabetic);
        let sign = if is_word { &found[0] } else { "<n>" };
        sign.to_owned()
    };
    CHANGING.replace_all(text, sign).into_owned()
}
