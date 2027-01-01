//! Puts entries together that say the same.

use std::collections::HashMap;

use super::entries::{Entry, Level};
use crate::tools::built_in::shape::shape;

/// The most different entries that are told apart.
const MOST: usize = 20_000;

/// How many of them are shown.
const SHOWN: usize = 20;

/// How many lines of an example are shown.
const EXAMPLE: usize = 12;

/// The entries so far.
#[derive(Default)]
pub(super) struct Groups {
    groups: HashMap<String, Group>,
    /// How many entries found no place.
    others: usize,
}

struct Group {
    first: Entry,
    last_line: usize,
    last_time: Option<String>,
    times: usize,
}

impl Groups {
    pub fn add(&mut self, entry: Entry) {
        let key = key(&entry);
        if let Some(group) = self.groups.get_mut(&key) {
            group.times += 1;
            group.last_line = entry.line;
            group.last_time = entry.time;
        } else if self.groups.len() == MOST {
            self.others += 1;
        } else {
            let group = Group {
                last_line: entry.line,
                last_time: entry.time.clone(),
                times: 1,
                first: entry,
            };
            self.groups.insert(key, group);
        }
    }

    /// The worst and most frequent first.
    pub fn text(self) -> String {
        let mut groups: Vec<_> = self.groups.into_values().collect();
        groups.sort_by_key(|group| {
            let level = std::cmp::Reverse(group.first.level);
            (level, std::cmp::Reverse(group.times), group.first.line)
        });
        let more = groups.len().saturating_sub(SHOWN);
        let shown = (1..).zip(groups.iter().take(SHOWN));
        let mut shown: Vec<_> = shown.map(|(number, group)| group.text(number)).collect();
        if more > 0 || self.others > 0 {
            shown.push(format!(
                "[{more} more kinds, which are rarer or less bad, and {} entries that were not sorted. Use from and to, or find.]",
                self.others
            ));
        }
        shown.join("\n\n")
    }
}

impl Group {
    fn text(&self, number: usize) -> String {
        let level = match self.first.level {
            Level::Error => "error, ",
            Level::Warning => "warning, ",
            Level::Any => "",
        };
        let at = |line: usize, time: &Option<String>| match time {
            Some(time) => format!("line {line} ({time})"),
            None => format!("line {line}"),
        };
        let first = at(self.first.line, &self.first.time);
        let when = if self.times == 1 {
            format!("once, in {first}")
        } else {
            let last = at(self.last_line, &self.last_time);
            format!("{} times, from {first} to {last}", self.times)
        };
        let lines: Vec<_> = self.first.text.lines().take(EXAMPLE).collect();
        format!("{number}. {level}{when}:\n{}", lines.join("\n"))
    }
}

/// What entries have in common that say the same: the first line without its numbers, and the error under it.
fn key(entry: &Entry) -> String {
    let mut lines = entry.text.lines();
    let first = lines.next().unwrap_or_default();
    let under = |line: &&str| !line.starts_with([' ', '\t']) && !line.trim().is_empty();
    let error = lines.rfind(under).unwrap_or_default();
    format!("{:?} {}\n{}", entry.level, shape(first), shape(error))
}
