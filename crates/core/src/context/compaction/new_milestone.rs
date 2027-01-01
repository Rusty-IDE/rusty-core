//! Begins each milestone of a plan afresh.

use super::{Compaction, Summary};
use crate::{
    context::{
        compose::work_notes,
        conversation::{ends_step, last_result_beside, View},
    },
    protocol::{Entry, SavedEntry},
};

const TEXT: &str = "\
A milestone ended, and the conversation until then is left out. What counts of it follows here. Read files again when you need them, \
and begin with a new task list.";

/// What stands for everything before the current milestone of a plan. `None` when that is so already, or when there is no such
/// milestone.
///
/// No model writes it: the plan, the reports about the earlier milestones and the names of files come from the work notes, which
/// every summary has. So it costs nothing, and the same chat always gives the same text.
pub(in crate::context) fn new_milestone(view: View<'_>) -> Option<Compaction> {
    let last = view.entries.last()?.number;
    let plan = work_notes(view.counting(last)).workflow?;
    if !plan.is_unfinished_plan() || plan.done.is_empty() {
        return None;
    }
    let ended = view
        .counting(last)
        .filter(|saved| ends_step(saved))
        .last()?;
    let up_to = last_result_beside(view.entries, ended.number);
    (Some(up_to) > view.summarised_up_to()).then(|| Compaction {
        at: up_to,
        summary: Some(Summary {
            up_to,
            text: with_messages(view),
        }),
        longest_output: None,
    })
}

/// What the user said while the plan was built can change it, and no report has to repeat it.
fn with_messages(view: View<'_>) -> String {
    let starts = |saved: &SavedEntry| {
        matches!(saved.entry, Entry::WorkflowStarted(_)) && !view.is_undone(saved)
    };
    let start = view.entries.iter().rposition(starts);
    let since = view.entries.iter().skip(start.unwrap_or_default());
    let mut messages = Vec::new();
    for saved in since.filter(|saved| !view.is_undone(saved)) {
        if let Entry::User(message) = &saved.entry {
            messages.push(format!("<message>\n{}\n</message>", message.text()));
        }
    }
    format!(
        "{TEXT}\n\nWhat the user wrote since the plan began:\n{}",
        messages.join("\n")
    )
}
