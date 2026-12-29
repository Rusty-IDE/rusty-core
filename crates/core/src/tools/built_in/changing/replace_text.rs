//! Replaces a piece of a text. Knows nothing about files.
//!
//! There is no "almost the same": of 166 saved edits whose text was not found, only 10 differed in spaces alone, and a
//! wrong guess would change the wrong place.

/// How many places are named when there are too many.
const PLACES_NAMED: usize = 5;

/// Which places to replace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Which {
    /// The only one. It is a problem when there are more.
    TheOnlyOne,
    /// Every one.
    All,
}

impl From<bool> for Which {
    fn from(everywhere: bool) -> Self {
        if everywhere {
            Self::All
        } else {
            Self::TheOnlyOne
        }
    }
}

/// The text with `old` replaced by `new`, or what is wrong.
pub(super) fn replace_text(
    text: &str,
    old: &str,
    new: &str,
    which: Which,
) -> Result<String, String> {
    if old.is_empty() {
        return Err("old_text is empty. Copy the text to replace from the file.".into());
    }
    let converted = with_line_ends_of(text, old);
    let old = if text.contains(&converted) {
        converted
    } else {
        old.into()
    };
    let lines = lines_with(text, &old);
    match (lines.len(), which) {
        (0, _) => Err("old_text is not in the file. Read the file again and copy the text exactly, spaces included.".into()),
        (1, _) | (_, Which::All) => Ok(text.replace(&old, &with_line_ends_of(text, new))),
        (count, Which::TheOnlyOne) => {
            let named: Vec<_> = lines.iter().take(PLACES_NAMED).map(usize::to_string).collect();
            let more = if count > PLACES_NAMED { " and more" } else { "" };
            Err(format!(
                "old_text is in the file {count} times (lines {}{more}). Add lines around it until it is there once, or \
                 set everywhere.",
                named.join(", ")
            ))
        }
    }
}

/// The line on which each place starts.
fn lines_with(text: &str, piece: &str) -> Vec<usize> {
    let line = |(place, _)| text[..place].matches('\n').count() + 1;
    text.match_indices(piece).map(line).collect()
}

/// The new text with the line ends of the file. Models write `\n`, and some files use `\r\n`.
pub(super) fn with_line_ends_of(file: &str, new: &str) -> String {
    let plain = new.replace("\r\n", "\n");
    if file.contains("\r\n") {
        plain.replace('\n', "\r\n")
    } else {
        new.into()
    }
}
