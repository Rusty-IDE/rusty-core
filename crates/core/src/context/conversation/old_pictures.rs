//! Leaves out pictures that the model has seen long ago.
//!
//! A picture costs as much as a long file, and some providers refuse more than a few. A page looks different after the next
//! change anyway.

use super::{visible::View, Seen};
use crate::protocol::{Entry, EntryNumber, HistoryItem, ToolOutcome};

/// The most pictures that are shown.
const MOST: usize = 4;

/// How many are left out at once. Each time what the model has read before changes, and the provider's cache begins again, so
/// this does not happen with every new picture.
const AT_ONCE: usize = 3;

const LEFT_OUT: &str =
    "[The picture that was here is left out by now. Take a new one when you need it.]";

/// The same history with only the newest pictures. After the conversation was shortened, only those stay that came since, or
/// that the model has not seen yet.
///
/// Pinned ones always stay and do not count.
pub(super) fn without_old_pictures(mut history: Vec<Seen>, view: &View<'_>) -> Vec<Seen> {
    let seen_up_to = seen_when_shortened(&history, view);
    let with_pictures: Vec<_> = history
        .iter_mut()
        .filter(|seen| !view.pinned.contains(&seen.number))
        .filter_map(|seen| Some((seen.number, with_picture(&mut seen.item)?)))
        .collect();
    let too_many = with_pictures.len().saturating_sub(MOST);
    let old = too_many.div_ceil(AT_ONCE) * AT_ONCE;
    for (place, (number, outcome)) in with_pictures.into_iter().enumerate() {
        if place < old || Some(number) < seen_up_to {
            leave_out(outcome);
        }
    }
    history
}

/// The last reply when the conversation was shortened. The model has seen everything before it.
fn seen_when_shortened(history: &[Seen], view: &View<'_>) -> Option<EntryNumber> {
    let at = view.compaction?.at;
    let replies = history
        .iter()
        .filter(|seen| matches!(seen.item, HistoryItem::Entry(Entry::Reply(_))));
    let before = replies
        .map(|seen| seen.number)
        .filter(|number| *number <= at);
    before.max()
}

fn with_picture(item: &mut HistoryItem) -> Option<&mut ToolOutcome> {
    match item {
        HistoryItem::Entry(Entry::ToolResult { outcome, .. }) => {
            let has_one = outcome.pictures().next().is_some();
            has_one.then_some(outcome)
        }
        HistoryItem::Entry(_) | HistoryItem::Summary(_) => None,
    }
}

fn leave_out(outcome: &mut ToolOutcome) {
    outcome.take_pictures();
    if let ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } = outcome {
        text.push('\n');
        text.push_str(LEFT_OUT);
    }
}
