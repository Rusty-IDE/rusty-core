//! What the model reads after the user decided about its changes.

use crate::protocol::{Entry, Note, Reason, RunOutcome, WorkspacePath};

pub(super) fn in_words(outcome: RunOutcome) -> Reason {
    match outcome {
        RunOutcome::Completed { .. } => Reason::new("the work was finished"),
        RunOutcome::Cancelled => Reason::new("the user stopped it"),
        RunOutcome::LimitReached(why)
        | RunOutcome::Stopped(why)
        | RunOutcome::UsedUp { why, .. }
        | RunOutcome::Failed(why) => why,
        RunOutcome::Interrupted => Reason::new("it broke off in the middle"),
    }
}

/// Tells the model which of its changes are not there.
pub(super) fn not_kept(left: &[WorkspacePath]) -> Entry {
    let text = "The user kept your changes, but not those of these files. They are as they were before your changes:";
    note(
        "not_kept",
        format!("{text} {}", names(left)),
        "the user left out some files",
    )
}

/// Tells the model that its changes are gone, when the chat about them still counts.
pub(super) fn all_undone(left: &[WorkspacePath]) -> Entry {
    let mut text = "The user looked at the result and undid your changes. The files are as they were before. What commands did \
                    outside the project was not undone."
        .to_owned();
    if !left.is_empty() {
        text.push_str(" The user kept what you changed in these, or a part of it: ");
        text.push_str(&names(left));
    }
    note("undone", text, "the user undid the changes")
}

/// Tells the model that a part of its changes is gone.
pub(super) fn part_undone(path: &WorkspacePath) -> Entry {
    let text = format!(
        "The user looked at your changes and undid some of them in {}. Read the file before you change it again, and do not make \
         these changes again unless the user asks for it.",
        path.as_str()
    );
    note("part_undone", text, "the user undid a part of the changes")
}

fn note(name: &str, text: String, reason: &str) -> Entry {
    Entry::Advice(Note {
        name: name.into(),
        text,
        reason: Reason::new(reason),
    })
}

fn names(files: &[WorkspacePath]) -> String {
    let files: Vec<_> = files.iter().map(WorkspacePath::as_str).collect();
    files.join(", ")
}
