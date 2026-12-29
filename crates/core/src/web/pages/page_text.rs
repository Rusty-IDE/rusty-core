//! Makes text of what a server sent.

use super::page_reader::Page;

/// Where lines of a page break, in letters.
const WIDTH: usize = 120;

/// What the name of a kind of data contains when it is text.
const TEXT_KINDS: [&str; 5] = ["text/", "json", "xml", "javascript", "yaml"];

/// The page as text, or why it has none.
///
/// Known weakness: letters beyond English are wrong on an old page that does not use UTF-8.
pub fn page_text(page: &Page) -> Result<String, String> {
    let is_text = page.kind.is_empty() || TEXT_KINDS.iter().any(|kind| page.kind.contains(kind));
    if !is_text {
        return Err(format!("it is no text but {}", page.kind));
    }
    let text = if page.kind.contains("html") {
        let text = html2text::from_read(page.body.as_slice(), WIDTH);
        text.map_err(|why| format!("it cannot be read: {why}"))?
    } else {
        String::from_utf8_lossy(&page.body).into_owned()
    };
    if text.trim().is_empty() {
        return Err("it has no text. Perhaps it only shows some with JavaScript".into());
    }
    Ok(text)
}
