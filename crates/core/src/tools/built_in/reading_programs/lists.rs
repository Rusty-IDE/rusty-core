//! The names and the texts in a program.

use std::sync::LazyLock;

use regex::bytes::Regex;

use super::program::{NameKind, Program};

/// The most lines of one answer.
const MOST_LINES: usize = 100;

/// The most characters of a text that are shown. Some compilers put all texts behind each other without an end.
const LONGEST_TEXT: usize = 200;

/// At least five characters in a row that can be read.
static TEXTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\t\P{C}]{5,}").unwrap_or_else(|error| unreachable!("{error}")));

/// The same in two bytes for each character, as Windows keeps them.
static WIDE_TEXTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)(?:[\x20-\x7E]\x00){5,}").unwrap_or_else(|error| unreachable!("{error}"))
});

/// The names in it, first what it uses of others.
pub(super) fn names(program: &Program, find: &str, skip: usize) -> String {
    let imports = program.imports.iter().map(|(name, library)| {
        let from = if library.is_empty() {
            String::new()
        } else {
            format!(" of {library}")
        };
        format!("used: {name}{from}")
    });
    let own = program.names.iter().filter_map(|(address, name)| {
        let what = match name.kind {
            NameKind::Function => "function",
            NameKind::Data => "data",
            NameKind::Imported => return None,
        };
        Some(format!("{address:#x} {what}: {}", name.text))
    });
    page(imports.chain(own), find, skip)
}

/// What can be read in its data.
pub(super) fn texts(program: &Program, find: &str, skip: usize) -> String {
    let sections = program.sections.iter().filter(|section| !section.is_code);
    let texts = sections.flat_map(|section| {
        let bytes = program.bytes_of(section);
        let line = |start: usize, text: &str| {
            let address = section.addresses.start + start as u64;
            format!("{address:#x} {}: {:?}", section.name, around(text, find))
        };
        let narrow = TEXTS.find_iter(bytes);
        let narrow = narrow
            .map(move |found| line(found.start(), &String::from_utf8_lossy(found.as_bytes())));
        let wide = WIDE_TEXTS.find_iter(bytes).map(move |found| {
            let letters = found.as_bytes().iter().copied().filter(|byte| *byte != 0);
            line(found.start(), &letters.map(char::from).collect::<String>())
        });
        narrow.chain(wide)
    });
    page(texts, find, skip)
}

/// A long text, only the part with what is looked for.
pub(super) fn around(text: &str, find: &str) -> String {
    let place = text.to_lowercase().find(&find.to_lowercase()).unwrap_or(0);
    let before = text.get(..place).unwrap_or_default().chars().count();
    let skip = before.saturating_sub(LONGEST_TEXT / 4);
    text.chars().skip(skip).take(LONGEST_TEXT).collect()
}

/// The lines with this text, without those that were shown already.
fn page(lines: impl Iterator<Item = String>, find: &str, skip: usize) -> String {
    let find = find.to_lowercase();
    let mut lines = lines
        .filter(|line| line.to_lowercase().contains(&find))
        .skip(skip);
    let shown: Vec<_> = lines.by_ref().take(MOST_LINES).collect();
    if shown.is_empty() {
        return "Nothing found.".into();
    }
    let mut text = shown.join("\n");
    let left = lines.count();
    if left > 0 {
        let next = skip + MOST_LINES;
        text += &format!("\n[{left} more. Use find to see fewer, or skip {next} to go on.]");
    }
    text
}
