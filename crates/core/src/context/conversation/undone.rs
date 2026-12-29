//! Work the user undid.

use crate::protocol::{
    Entry, EntryNumber, Fact, Reason, SavedEntry, ToolOutcome, Undone, WorkspacePath,
};

/// The entry to add after everything since `first` was undone.
pub fn undone(
    entries: &[SavedEntry],
    first: EntryNumber,
    why: Reason,
    left: Vec<WorkspacePath>,
) -> Entry {
    let since = entries.iter().filter(|saved| saved.number >= first);
    let mut commands = Vec::new();
    for fact in since
        .filter_map(|saved| outcome_in(&saved.entry))
        .flat_map(|o| o.facts())
    {
        if let Fact::CommandRan { command, .. } = fact {
            commands.push(command.clone());
        }
    }
    Entry::Undone(Undone {
        first,
        why,
        commands,
        left,
    })
}

fn outcome_in(entry: &Entry) -> Option<&ToolOutcome> {
    match entry {
        Entry::ToolResult { outcome, .. } => Some(outcome),
        Entry::JobFinished(job) => Some(&job.outcome),
        Entry::User(_)
        | Entry::Reply(_)
        | Entry::SkillChosen(_)
        | Entry::WorkflowStarted(_)
        | Entry::WorkflowLeft
        | Entry::Goal(_)
        | Entry::Advice(_)
        | Entry::Undone(_)
        | Entry::CarriedOver(_) => None,
    }
}

/// Whether this entry does not count any more.
pub(crate) fn is_undone(entries: &[SavedEntry], number: EntryNumber) -> bool {
    entries.iter().any(|saved| matches!(&saved.entry, Entry::Undone(undone) if (undone.first..saved.number).contains(&number)))
}

/// What the model reads.
pub(super) fn text(undone: &Undone) -> String {
    let Undone {
        why,
        commands,
        left,
        ..
    } = undone;
    let mut text = format!(
        "An attempt was made here and the user undid it. It ended like this: {}. The files are as they were before.",
        why.0
    );
    if !left.is_empty() {
        let left: Vec<_> = left.iter().map(WorkspacePath::as_str).collect();
        text.push_str(" Except these, which the user kept with your changes: ");
        text.push_str(&left.join(", "));
        text.push('.');
    }
    if !commands.is_empty() {
        text.push_str(" These commands ran, and what they did outside the project was not undone:");
        for command in commands {
            text.push_str("\n- ");
            text.push_str(command);
        }
    }
    text
}
