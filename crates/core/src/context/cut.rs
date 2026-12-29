//! Shortens a text.

/// The text with its middle left out when it has more than `most` characters. The beginning says what it is, and the
/// end often holds the error.
pub(crate) fn cut_middle(text: &str, most: usize) -> String {
    let length = text.chars().count();
    if length <= most {
        return text.into();
    }
    let end = most / 3;
    let begin: String = text.chars().take(most - end).collect();
    let rest: String = text.chars().skip(length - end).collect();
    let cut = length - most;
    format!("{begin}\n[... {cut} characters left out ...]\n{rest}")
}
