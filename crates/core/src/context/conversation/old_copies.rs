//! Finds copies of a file that a later copy replaced. In saved runs they were a quarter of all tool output.

use std::collections::BTreeMap;

use crate::protocol::{Entry, EntryNumber, Fact, FilePart, SavedEntry, ToolOutcome, WorkspacePath};

/// The tool results that hold only parts of one file, all of which a later result holds again.
///
/// It goes by `Fact::FileRead` and never by the name of a tool.
pub(super) fn old_copies<'a>(
    entries: impl Iterator<Item = &'a SavedEntry>,
) -> BTreeMap<EntryNumber, WorkspacePath> {
    let copies: Vec<_> = entries.filter_map(copy).collect();
    let is_replaced = |(place, (_, path, parts)): &(usize, &Copy<'_>)| {
        let mut later = copies[place + 1..]
            .iter()
            .filter(|(_, other, _)| other == path);
        later.any(|(_, _, again)| {
            parts
                .iter()
                .all(|part| again.iter().any(|a| holds(a, part)))
        })
    };
    let replaced = copies.iter().enumerate().filter(is_replaced);
    replaced
        .map(|(_, (number, path, _))| (*number, (*path).clone()))
        .collect()
}

type Copy<'a> = (EntryNumber, &'a WorkspacePath, Vec<&'a FilePart>);

fn copy(saved: &SavedEntry) -> Option<Copy<'_>> {
    let Entry::ToolResult {
        outcome: ToolOutcome::Done { facts, .. },
        ..
    } = &saved.entry
    else {
        return None;
    };
    let mut only = None;
    let mut parts = Vec::new();
    for fact in facts {
        let Fact::FileRead { path, part, .. } = fact else {
            return None;
        };
        if *only.get_or_insert(path) != path {
            return None;
        }
        parts.push(part);
    }
    Some((saved.number, only?, parts))
}

fn holds(new: &FilePart, old: &FilePart) -> bool {
    match (new, old) {
        (FilePart::Whole, _) => true,
        (FilePart::Lines { .. }, FilePart::Whole) => false,
        (FilePart::Lines { from, to }, FilePart::Lines { from: a, to: b }) => from <= a && b <= to,
    }
}
