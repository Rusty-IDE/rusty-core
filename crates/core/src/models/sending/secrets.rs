//! What a key or password looks like.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

/// What stands in place of a secret.
const HIDDEN: &str = "[REDACTED]";

/// Keys with a form of their own, and the places where any text is a secret. What comes before the secret is `before`.
const FORMS: [&str; 4] = [
    r"\b(?:sk-[\w-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|glpat-[\w-]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16})\b",
    r"\beyJ[\w-]{5,}\.[\w-]{5,}\.[\w-]{5,}\b",
    r"(?i)(?P<before>authorization\s*:\s*(?:bearer|basic)\s+)[\w.~+/-]{8,}={0,2}",
    r"(?i)(?P<before>://[^:/@\s]+:)[^@/\s$]{8,}",
];

/// Names that a secret often follows, such as `password = `. Code has them everywhere, so the value counts too.
const NAMED: &str = r#"(?i)(?P<before>\b(?:password|passwd|pwd|token|api[_-]?key|secret)["']?\s*[=:]\s*["']?)(?P<value>[\w\-+/=!@#$%^&*.~]{8,})"#;

static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let forms = FORMS.into_iter().chain([NAMED]);
    // A pattern that does not compile would be left out. A test makes sure that all of them do.
    forms.filter_map(|form| Regex::new(form).ok()).collect()
});

/// The text without its secrets, or `None` when there is none in it.
///
/// Known weakness: it finds known forms only. A password without a digit, or one in a sentence, is not found.
pub fn hide(text: &str) -> Option<String> {
    let mut hidden = None;
    for pattern in PATTERNS.iter() {
        let seen = hidden.as_deref().unwrap_or(text);
        let mut found = false;
        let replaced = pattern.replace_all(seen, |captures: &Captures<'_>| {
            if captures
                .name("value")
                .is_some_and(|value| !looks_secret(value.as_str()))
            {
                return captures[0].to_owned();
            }
            found = true;
            let before = captures.name("before").map_or("", |before| before.as_str());
            format!("{before}{HIDDEN}")
        });
        let replaced = replaced.into_owned();
        if found {
            hidden = Some(replaced);
        }
    }
    hidden
}

/// Whether a value after a name such as `password` is a secret and not code. In our own projects 194 of 204 such values
/// were code, such as `apiKey: draft.apiKey`. Hiding those would leave the model with broken files.
fn looks_secret(value: &str) -> bool {
    let has = |wanted: fn(&char) -> bool| value.chars().any(|letter| wanted(&letter));
    let is_path = value.split_once('.').is_some_and(|(object, _)| {
        !object.is_empty()
            && object
                .chars()
                .all(|letter| letter.is_alphabetic() || letter == '_')
    });
    has(char::is_ascii_digit) && has(char::is_ascii_alphabetic) && !is_path
}

/// Hides the secrets in every text of a value, and says how many texts had one.
pub fn hide_in(value: &mut Value) -> usize {
    match value {
        Value::String(text) => match hide(text) {
            Some(hidden) => {
                *text = hidden;
                1
            }
            None => 0,
        },
        Value::Array(items) => items.iter_mut().map(hide_in).sum(),
        Value::Object(fields) => fields.iter_mut().map(|(_, field)| hide_in(field)).sum(),
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
    }
}

#[cfg(test)]
pub fn all_patterns_work() -> bool {
    PATTERNS.len() == FORMS.len() + 1
}
