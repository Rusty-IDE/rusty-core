//! Says how an input was made.

use super::{size_of_item, FixedParts};
use crate::{
    context::{
        compaction::{Compaction, Shortened},
        conversation::{shown, View},
    },
    protocol::{
        BuildReport, CompactionReport, HistoryItem, ModelInput, Origin, PartName, PartOutcome,
        PartReport, Reason, SavedEntry, Tokens,
    },
};

/// The report on an input, with its size and how much the model accepts. `last` is the input before it in this run.
pub(in crate::context) fn build_report(
    fixed: FixedParts,
    (total, window): (Tokens, Tokens),
    compaction: Option<&Compaction>,
    last: Option<&ModelInput>,
    now: &ModelInput,
) -> BuildReport {
    let history = PartReport {
        name: PartName("history".into()),
        origin: Origin::Run,
        size: Tokens(now.history.iter().map(|item| size_of_item(item).0).sum()),
        outcome: match compaction {
            Some(_) => PartOutcome::Shortened(Reason::new("the conversation was shortened")),
            None => PartOutcome::Included,
        },
    };
    let mut parts = fixed.before_history;
    parts.push(history);
    parts.extend(fixed.after_history);
    BuildReport {
        parts,
        total,
        window,
        changed: last.map_or_else(Vec::new, |last| changed(last, now)),
    }
}

/// The parts that are not the same as last time. A history that only grew is the same.
fn changed(last: &ModelInput, now: &ModelInput) -> Vec<PartName> {
    let parts = [
        ("instructions", last.instructions != now.instructions),
        ("tools", last.tools != now.tools),
        ("history", !now.history.starts_with(&last.history)),
    ];
    let changed = parts.into_iter().filter(|(_, is_changed)| *is_changed);
    changed.map(|(name, _)| PartName(name.into())).collect()
}

/// The report on a conversation that is now shown in a shorter form.
pub(in crate::context) fn compaction_report(
    view: View<'_>,
    before: Tokens,
    shortened: Shortened,
) -> CompactionReport {
    let history = view.history();
    let is_whole = |saved: &&SavedEntry| {
        let whole = HistoryItem::Entry(shown(saved.entry.clone()));
        history
            .iter()
            .any(|seen| seen.number == saved.number && seen.item == whole)
    };
    let all = view.counting(shortened.compaction.at).count();
    let whole: Vec<_> = view
        .counting(shortened.compaction.at)
        .filter(is_whole)
        .collect();
    let is_older = |saved: &&&SavedEntry| Some(saved.number) <= view.summarised_up_to();
    CompactionReport {
        before,
        after: shortened.size,
        entries: all - whole.len(),
        kept: whole.iter().filter(is_older).count(),
        usage: shortened.usage,
        method: shortened.method,
    }
}
