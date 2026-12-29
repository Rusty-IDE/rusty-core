//! Finds the cheapest way to make a conversation fit.

use super::{summarise::summarise, Compaction, Summary};
use crate::{
    context::{
        compose::{size_of_history, size_of_item},
        conversation::View,
    },
    protocol::{
        CompactionMethod, Entry, EntryNumber, HistoryItem, Model, RunScope, SavedEntry, Tokens,
        Usage,
    },
};

/// The newest entries that a summary never covers.
const NEWEST_KEPT: usize = 6;

/// How much of each tool result is shown when a summary is not enough, in characters.
const OUTPUT_CUTS: [usize; 3] = [20_000, 4_000, 1_000];

/// Stands in for a summary nobody could write.
const LEFT_OUT: &str = "The older part of this conversation was left out, because it no longer fits. Read files again \
                        when you need them.";

/// The sizes shortening works with.
#[derive(Debug, Clone, Copy)]
pub(in crate::context) struct Limits {
    /// Everything that is not the history.
    pub fixed: Tokens,
    /// Small enough, so that the conversation is not shortened again soon.
    pub enough: Tokens,
    /// How much of the newest part a summary leaves alone.
    pub newest: Tokens,
}

/// A shorter form of a conversation. It may still not be small enough.
#[derive(Debug)]
pub(in crate::context) struct Shortened {
    pub compaction: Compaction,
    pub size: Tokens,
    pub method: CompactionMethod,
    pub usage: Usage,
}

/// Shortens a conversation: leaves out old copies of files, then puts a summary in place of older entries, then cuts
/// long tool output. Stops as soon as it is small enough.
///
/// `None` when the conversation is empty.
pub(in crate::context) async fn shorten(
    view: View<'_>,
    limits: Limits,
    summariser: &dyn Model,
    scope: &RunScope,
) -> Option<Shortened> {
    let earlier = view.compaction.and_then(|made| made.summary.clone());
    let mut compaction = Compaction {
        at: view.entries.last()?.number,
        summary: earlier.clone(),
        longest_output: None,
    };
    let mut method = CompactionMethod::OldCopies;
    let mut usage = Usage::default();
    if size(view, &compaction, limits) > limits.enough {
        if let Some(up_to) = newest_part(view, limits.newest) {
            let older = between(view, earlier.as_ref(), up_to);
            let written = summarise(earlier.as_ref(), &older, summariser, scope).await;
            usage = written.usage;
            method = match written.text {
                Some(_) => CompactionMethod::Summary,
                None => CompactionMethod::LeftOut,
            };
            let text = written.text.unwrap_or_else(|| without_summary(earlier));
            compaction.summary = Some(Summary { up_to, text });
        }
    }
    for longest in OUTPUT_CUTS {
        if size(view, &compaction, limits) <= limits.enough {
            break;
        }
        compaction.longest_output = Some(longest);
    }
    Some(Shortened {
        size: size(view, &compaction, limits),
        compaction,
        method,
        usage,
    })
}

fn size(view: View<'_>, compaction: &Compaction, limits: Limits) -> Tokens {
    let shorter = View {
        compaction: Some(compaction),
        ..view
    };
    size_of_history(&shorter.history(), limits.fixed, Some(compaction.at))
}

/// The entries that are new since the last summary.
fn between<'a>(
    view: View<'a>,
    earlier: Option<&Summary>,
    up_to: EntryNumber,
) -> Vec<&'a SavedEntry> {
    let after = earlier.map(|summary| summary.up_to);
    let counting = view.counting(up_to);
    counting
        .filter(|saved| Some(saved.number) > after)
        .collect()
}

/// The last entry before the newest part, which stays as it is. `None` when there is nothing older that is new.
///
/// The newest part never begins with a tool result, because that would separate it from its call.
fn newest_part(view: View<'_>, room: Tokens) -> Option<EntryNumber> {
    let last = view.entries.last()?.number;
    let counting: Vec<_> = view.counting(last).collect();
    let mut size = 0;
    let mut start = counting.len();
    for (place, saved) in counting.iter().enumerate().rev() {
        size += size_of_item(&HistoryItem::Entry(saved.entry.clone())).0;
        if counting.len() - place > NEWEST_KEPT && size > room.0 {
            break;
        }
        start = place;
    }
    while matches!(counting.get(start)?.entry, Entry::ToolResult { .. }) {
        start = start.checked_sub(1)?;
    }
    let up_to = counting.get(start.checked_sub(1)?)?.number;
    (Some(up_to) > view.summarised_up_to()).then_some(up_to)
}

/// Keeps the earlier summary, because it is still true.
fn without_summary(earlier: Option<Summary>) -> String {
    match earlier {
        Some(Summary { text, .. }) if text.contains(LEFT_OUT) => text,
        Some(Summary { text, .. }) => format!("{text}\n\n{LEFT_OUT}"),
        None => LEFT_OUT.into(),
    }
}
