//! Lines of a file.

use schemars::JsonSchema;
use serde::Deserialize;

/// The most separate parts of a file in one answer.
pub(super) const MOST_PARTS: usize = 16;

/// Some lines, counted from 1, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
pub(in super::super) struct LineRange {
    /// The first line.
    pub from: usize,
    /// The last line.
    pub to: usize,
}

impl LineRange {
    /// How many lines it has.
    pub fn count(self) -> usize {
        self.to + 1 - self.from
    }

    /// Whether this line is one of them.
    pub fn contains(self, line: usize) -> bool {
        (self.from..=self.to).contains(&line)
    }
}

/// Lines that fit into a limit, and those that did not.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in super::super) struct Fitted {
    /// What to show, in the order of the file.
    pub shown: Vec<LineRange>,
    /// What was asked for too.
    pub left_out: Vec<LineRange>,
}

/// Puts ranges in order, joins those that touch, and keeps the first `most` lines. `total` is the length of the file.
pub(in super::super) fn fit(ranges: Vec<LineRange>, total: usize, most: usize) -> Fitted {
    let mut fitted = Fitted::default();
    let mut room = most;
    for range in joined(ranges, total) {
        if room == 0 || fitted.shown.len() == MOST_PARTS {
            fitted.left_out.push(range);
            continue;
        }
        let last = range.to.min(range.from + room - 1);
        let shown = LineRange { to: last, ..range };
        room -= shown.count();
        fitted.shown.push(shown);
        if last < range.to {
            fitted.left_out.push(LineRange {
                from: last + 1,
                ..range
            });
        }
    }
    fitted
}

/// The ranges in order, without overlaps. Lines the file does not have are dropped.
fn joined(mut ranges: Vec<LineRange>, total: usize) -> Vec<LineRange> {
    ranges.sort_unstable();
    let mut joined: Vec<LineRange> = Vec::new();
    for range in ranges {
        let range = LineRange {
            from: range.from.max(1),
            to: range.to.min(total),
        };
        if range.from > range.to {
            continue;
        }
        match joined.last_mut() {
            Some(last) if range.from <= last.to + 1 => last.to = last.to.max(range.to),
            Some(_) | None => joined.push(range),
        }
    }
    joined
}
