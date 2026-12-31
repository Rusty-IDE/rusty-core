//! Does not show the model again what it sees already.
//!
//! In a real run, 40% of what the tools said were files, often the same ones again and again. Only the new copy becomes
//! shorter, so what the model has read before stays the same, and with it the provider's cache.

use std::collections::HashMap;

use super::{shown::gives_instructions, Seen};
use crate::protocol::{Entry, Fact, FilePart, HistoryItem, ToolOutcome, WorkspacePath};

/// A shorter result is shown again, since pointing to the earlier one would save little.
const SHORT: usize = 1_000;

/// What the model sees of the earlier results.
#[derive(Default)]
struct Known<'a> {
    /// Whether the last one with this text was shown whole.
    whole: HashMap<&'a str, bool>,
    /// The last copy of each file that was shown whole.
    files: HashMap<&'a WorkspacePath, &'a str>,
}

/// The same history, where a result that repeats an earlier one only points to it. Of a file that changed since, only the
/// changed lines are shown.
///
/// `stays` tells which results are shown as they are.
pub(super) fn without_repeats(mut history: Vec<Seen>, stays: impl Fn(&Seen) -> bool) -> Vec<Seen> {
    let mut known = Known::default();
    let mut shorter = Vec::new();
    for (place, seen) in history.iter().enumerate() {
        let HistoryItem::Entry(Entry::ToolResult { outcome, .. }) = &seen.item else {
            continue;
        };
        let ToolOutcome::Done { text, facts } = outcome else {
            continue;
        };
        if text.len() < SHORT || gives_instructions(outcome) || stays(seen) {
            continue;
        }
        shorter.extend(known.add(text, facts).map(|text| (place, text)));
    }
    for (place, short) in shorter {
        if let HistoryItem::Entry(Entry::ToolResult {
            outcome: ToolOutcome::Done { text, .. },
            ..
        }) = &mut history[place].item
        {
            *text = short;
        }
    }
    history
}

impl<'a> Known<'a> {
    /// What is shown instead of this result, if not all of it.
    ///
    /// When the model asks once more after that, it needs the text, and gets it.
    fn add(&mut self, text: &'a str, facts: &'a [Fact]) -> Option<String> {
        let file = match facts {
            [Fact::FileRead {
                path,
                part: FilePart::Whole,
                ..
            }] => Some(path),
            _ => None,
        };
        let shorter = match self.whole.get(text) {
            Some(true) => Some(pointer(text)),
            Some(false) => None,
            None => file
                .and_then(|file| self.files.get(file))
                .and_then(|before| only_changed(before, text)),
        };
        self.whole.insert(text, shorter.is_none());
        if let (Some(file), None) = (file, &shorter) {
            self.files.insert(file, text);
        }
        shorter
    }
}

fn pointer(text: &str) -> String {
    let start: String = text
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect();
    format!(
        "{start}\n[This is word for word the same as the earlier result in this conversation that begins with this line, so it \
         is not repeated.]"
    )
}

/// The lines of a file that are not as they were before. `None` when most are new, or when these are not two whole files as
/// `read_file` shows them: a line about the file, a line with the numbers of the lines, and the file.
fn only_changed(before: &str, now: &str) -> Option<String> {
    let (_, before) = file_in(before)?;
    let (about, now) = file_in(now)?;
    let start = count_equal(before.iter().zip(&now));
    let end = count_equal(before[start..].iter().rev().zip(now[start..].iter().rev()));
    let old = start + 1..before.len() - end + 1;
    let new = start + 1..now.len() - end + 1;
    if new.len() * 2 > now.len() {
        return None;
    }
    let was = if old.is_empty() {
        format!("after line {start}, lines were added")
    } else {
        format!("lines {}-{} are different", old.start, old.end - 1)
    };
    let is = if new.is_empty() {
        "They are gone now.".into()
    } else {
        format!(
            "Now this is there:\n[lines {}-{}]\n{}",
            new.start,
            new.end - 1,
            now[start..now.len() - end].join("\n")
        )
    };
    Some(format!(
        "{about}\n[All of the file is shown earlier in this conversation. Since then only this changed: {was}.]\n{is}"
    ))
}

fn file_in(text: &str) -> Option<(&str, Vec<&str>)> {
    let mut lines = text.lines();
    let about = lines.next()?;
    lines.next()?.starts_with("[lines 1-").then_some(())?;
    Some((about, lines.collect()))
}

fn count_equal<'a>(pairs: impl Iterator<Item = (&'a &'a str, &'a &'a str)>) -> usize {
    pairs.take_while(|(one, other)| one == other).count()
}
