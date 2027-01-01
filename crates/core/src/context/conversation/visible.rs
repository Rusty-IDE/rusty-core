//! What the model sees of a conversation.
//!
//! The saved entries never change. This works out the history from them, always in the same way, so the provider's cache
//! keeps working. In this order:
//! 1. Undone work is hidden. A short note tells about it.
//! 2. A summary stands for older entries. The first request stays before it, and the latest one after it.
//! 3. Old copies of files and very long output are shortened, as the compaction says.
//! 4. What a tool said twice is shown once, see `repeats.rs`.
//! 5. Old pictures are left out, see `old_pictures.rs`.
//! 6. A tool call without a result, such as after a crash, gets one that says so.
//!
//! **Pinned entries are always there, word for word**, whatever the other rules say.

use std::collections::BTreeMap;

use super::{
    is_undone,
    old_copies::old_copies,
    old_pictures::without_old_pictures,
    repeats::without_repeats,
    shown::{alone, shown, with_cut_texts},
};
use crate::{
    context::{compaction::Compaction, compose::work_notes},
    protocol::{
        CallId, Entry, EntryNumber, HistoryItem, SavedEntry, ToolOutcome, ToolProblem,
        WorkspacePath,
    },
};

/// A conversation with everything that decides what is seen of it.
#[derive(Clone, Copy)]
pub(in crate::context) struct View<'a> {
    pub entries: &'a [SavedEntry],
    pub pinned: &'a [EntryNumber],
    pub compaction: Option<&'a Compaction>,
}

/// One item of the history, and the entry it comes from.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::context) struct Seen {
    /// For a summary, the last entry it stands for.
    pub number: EntryNumber,
    pub item: HistoryItem,
}

impl<'a> View<'a> {
    /// The history as the model reads it.
    pub fn history(&self) -> Vec<Seen> {
        let (first_request, latest_request) = self.requests();
        let up_to = self.summarised_up_to();
        let copies = self.old_copies();
        let (mut first, mut rest) = (Vec::new(), Vec::new());
        for saved in self.entries {
            let is_first = first_request == Some(saved.number);
            let is_covered = Some(saved.number) <= up_to;
            let is_request = is_first || latest_request == Some(saved.number);
            let entry = if self.is_undone(saved) || (is_covered && !is_request) {
                self.is_pinned(saved).then(|| alone(&saved.entry)).flatten()
            } else {
                Some(self.shortened(saved, &copies))
            };
            let seen = entry.map(|entry| Seen {
                number: saved.number,
                item: HistoryItem::Entry(entry),
            });
            if is_covered && is_first {
                first.extend(seen);
            } else {
                rest.extend(seen);
            }
        }
        first.extend(self.summary());
        first.extend(rest);
        let history = without_repeats(first, |seen| self.stays(seen));
        with_every_result(without_old_pictures(history, self))
    }

    pub fn is_pinned(&self, saved: &SavedEntry) -> bool {
        self.pinned.contains(&saved.number)
    }

    /// Whether a result is shown as it is. The user pinned it, or it was cut and cannot stand for a later one.
    fn stays(&self, seen: &Seen) -> bool {
        let cut = self.compaction.filter(|made| made.longest_output.is_some());
        self.pinned.contains(&seen.number) || cut.is_some_and(|made| seen.number <= made.at)
    }

    /// The user's choice of a skill still counts, see [`ChatSkills`](super::ChatSkills).
    pub fn is_undone(&self, saved: &SavedEntry) -> bool {
        !matches!(saved.entry, Entry::SkillChosen(_)) && is_undone(self.entries, saved.number)
    }

    /// The last entry the summary stands for.
    pub fn summarised_up_to(&self) -> Option<EntryNumber> {
        Some(self.compaction?.summary.as_ref()?.up_to)
    }

    /// Everything that counts, up to an entry.
    pub fn counting(self, up_to: EntryNumber) -> impl Iterator<Item = &'a SavedEntry> {
        let entries = self.entries.iter();
        entries.filter(move |saved| saved.number <= up_to && !self.is_undone(saved))
    }

    /// The first request, and the latest one a summary covers. They say what the work is about, so they always stay.
    fn requests(&self) -> (Option<EntryNumber>, Option<EntryNumber>) {
        let is_request =
            |saved: &&SavedEntry| matches!(saved.entry, Entry::User(_)) && !self.is_undone(saved);
        let mut requests = self.entries.iter().filter(is_request);
        let first = requests.next().map(|saved| saved.number);
        let mut covered = requests.filter(|saved| Some(saved.number) <= self.summarised_up_to());
        (first, covered.next_back().map(|saved| saved.number))
    }

    fn summary(&self) -> Option<Seen> {
        let summary = self.compaction?.summary.as_ref()?;
        let notes = work_notes(self.counting(summary.up_to)).to_string();
        Some(Seen {
            number: summary.up_to,
            item: HistoryItem::Summary(format!("{}\n\n{notes}", summary.text).trim().into()),
        })
    }

    fn old_copies(&self) -> BTreeMap<EntryNumber, WorkspacePath> {
        match self.compaction {
            Some(compaction) => old_copies(self.counting(compaction.at)),
            None => BTreeMap::new(),
        }
    }

    fn shortened(
        &self,
        saved: &SavedEntry,
        copies: &BTreeMap<EntryNumber, WorkspacePath>,
    ) -> Entry {
        let entry = saved.entry.clone();
        let compaction = self.compaction.filter(|made| saved.number <= made.at);
        let (Some(compaction), false) = (compaction, self.is_pinned(saved)) else {
            return shown(entry);
        };
        if let (Some(path), Entry::ToolResult { call, .. }) = (copies.get(&saved.number), &entry) {
            let text = format!("Left out, because {} was read again later.", path.as_str());
            return Entry::ToolResult {
                call: call.clone(),
                outcome: ToolOutcome::Done {
                    text,
                    facts: Vec::new(),
                },
            };
        }
        match compaction.longest_output {
            Some(longest) => shown(with_cut_texts(entry, longest)),
            None => shown(entry),
        }
    }
}

/// Providers refuse a history in which a tool call has no result.
fn with_every_result(history: Vec<Seen>) -> Vec<Seen> {
    let mut complete = Vec::new();
    let mut open: Vec<CallId> = Vec::new();
    for seen in history {
        if let HistoryItem::Entry(Entry::ToolResult { call, .. }) = &seen.item {
            open.retain(|waiting| waiting != call);
        } else {
            complete.extend(open.drain(..).map(|call| interrupted(call, seen.number)));
        }
        if let HistoryItem::Entry(Entry::Reply(reply)) = &seen.item {
            open = reply
                .tool_calls()
                .into_iter()
                .map(|call| call.call)
                .collect();
        }
        complete.push(seen);
    }
    let last = complete.last().map_or(EntryNumber(0), |seen| seen.number);
    complete.extend(open.into_iter().map(|call| interrupted(call, last)));
    complete
}

fn interrupted(call: CallId, number: EntryNumber) -> Seen {
    let outcome = ToolOutcome::Failed {
        problem: ToolProblem::Interrupted,
        text: "It was interrupted and may have partly run. Check before you rely on it.".into(),
        facts: Vec::new(),
    };
    Seen {
        number,
        item: HistoryItem::Entry(Entry::ToolResult { call, outcome }),
    }
}
