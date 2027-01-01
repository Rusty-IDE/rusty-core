//! Finds where the steps of a workflow ended.

use super::is_undone;
use crate::protocol::{DoneStep, Entry, EntryNumber, Fact, PointId, SavedEntry};

/// The step that ended with this entry.
fn step_ended_by(saved: &SavedEntry) -> Option<&DoneStep> {
    let Entry::ToolResult { outcome, .. } = &saved.entry else {
        return None;
    };
    outcome.facts().iter().find_map(|fact| {
        if let Fact::WorkflowStepEnded(step) = fact {
            Some(step)
        } else {
            None
        }
    })
}

/// Whether a step ended here.
pub(in crate::context) fn ends_step(saved: &SavedEntry) -> bool {
    step_ended_by(saved).is_some()
}

/// The last result of the reply that also asked for this one. Results belong to their reply, so nothing may come between them.
pub(in crate::context) fn last_result_beside(
    entries: &[SavedEntry],
    result: EntryNumber,
) -> EntryNumber {
    let after = entries.iter().skip_while(|saved| saved.number <= result);
    let beside = after.take_while(|saved| matches!(saved.entry, Entry::ToolResult { .. }));
    beside.last().map_or(result, |saved| saved.number)
}

/// The first entry after the milestone with this point. `None` when it does not count any more, or when nothing came
/// after it.
pub(crate) fn after_point(entries: &[SavedEntry], point: PointId) -> Option<EntryNumber> {
    let has_point = |saved: &&SavedEntry| {
        step_ended_by(saved).is_some_and(|step| step.point == Some(point))
            && !is_undone(entries, saved.number)
    };
    let end = last_result_beside(entries, entries.iter().find(has_point)?.number);
    let mut after = entries.iter().filter(|saved| {
        let counts = !matches!(saved.entry, Entry::Undone(_)) && !is_undone(entries, saved.number);
        saved.number > end && counts
    });
    after.next().map(|saved| saved.number)
}
