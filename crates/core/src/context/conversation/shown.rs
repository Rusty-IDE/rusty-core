//! One entry, as the model reads it.

use super::{chat_skills::skill_opened_by, undone};
use crate::{
    context::cut::cut_middle,
    goals::about_change,
    protocol::{
        Entry, Fact, MessagePart, Note, OpenWorkflow, Reason, Reply, ReplyPart, StopReason,
        ToolOutcome, Usage,
    },
    workflows::whole_workflow,
};

/// How much longer than a tool result a message of the user may be. Their words matter more.
const USER_FACTOR: usize = 8;

/// An entry as the model reads it when nothing is shortened. What only the core knows becomes plain text, so that
/// providers need not know them.
pub(in crate::context) fn shown(entry: Entry) -> Entry {
    match entry {
        Entry::Undone(undone) => note("undone", undone::text(&undone), "the user undid the work"),
        Entry::SkillChosen(skill) => {
            let text = format!(
                "The user chose the skill \"{}\", and it is open now. Its instructions stand before the conversation. Those of \
                 other skills do not count any more.",
                skill.0
            );
            note("chosen-skill", text, "the user chose another skill")
        }
        Entry::WorkflowStarted(workflow) => {
            let text = whole_workflow(&OpenWorkflow::new(workflow));
            note("workflow", text, "the user started a workflow")
        }
        Entry::WorkflowLeft => {
            let text = "The user gave up the workflow. Do not go on with its steps.";
            note("workflow", text.into(), "the user gave up the workflow")
        }
        Entry::Goal(change) => note(
            "goal",
            about_change(&change),
            "it is about the goal of the chat",
        ),
        Entry::CarriedOver(notes) => {
            let why = "the chat was converted from an older version";
            note("earlier", notes.to_string(), why)
        }
        Entry::Reply(mut reply) if reply.stop == StopReason::Stopped => {
            let note = "[The user stopped this reply here.]";
            reply.parts.push(ReplyPart::Text(note.into()));
            Entry::Reply(reply)
        }
        other @ (Entry::User(_)
        | Entry::Reply(_)
        | Entry::ToolResult { .. }
        | Entry::JobFinished(_)
        | Entry::Advice(_)) => other,
    }
}

fn note(name: &str, text: String, reason: &str) -> Entry {
    Entry::Advice(Note {
        name: name.into(),
        text,
        reason: Reason::new(reason),
    })
}

/// A pinned entry whose neighbours are hidden. A tool call and its result would no longer be together, so only what was
/// said stays. `None` when nothing was said.
pub(super) fn alone(entry: &Entry) -> Option<Entry> {
    let result = |text: &str| {
        let text = format!("The user pinned this result of a tool:\n{text}");
        note("pinned", text, "the user pinned it")
    };
    match entry {
        Entry::Reply(reply) => {
            let text = reply.text();
            (!text.is_empty()).then(|| {
                Entry::Reply(Reply {
                    parts: vec![ReplyPart::Text(text)],
                    stop: reply.stop.clone(),
                    usage: Usage::default(),
                    keep: None,
                })
            })
        }
        Entry::ToolResult { outcome, .. } => Some(result(text_of(outcome))),
        Entry::User(_)
        | Entry::JobFinished(_)
        | Entry::SkillChosen(_)
        | Entry::WorkflowStarted(_)
        | Entry::WorkflowLeft
        | Entry::Goal(_)
        | Entry::Advice(_)
        | Entry::Undone(_)
        | Entry::CarriedOver(_) => Some(shown(entry.clone())),
    }
}

/// The entry with the middle of long texts left out, but never of instructions.
pub(super) fn with_cut_texts(mut entry: Entry, longest: usize) -> Entry {
    let cut = |outcome: &mut ToolOutcome| {
        if let ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } = outcome {
            *text = cut_middle(text, longest);
        }
    };
    match &mut entry {
        Entry::ToolResult { outcome, .. } if !gives_instructions(outcome) => cut(outcome),
        Entry::JobFinished(job) => cut(&mut job.outcome),
        Entry::User(message) => {
            for MessagePart::Text(text) in &mut message.parts {
                *text = cut_middle(text, longest * USER_FACTOR);
            }
        }
        Entry::ToolResult { .. }
        | Entry::Reply(_)
        | Entry::SkillChosen(_)
        | Entry::WorkflowStarted(_)
        | Entry::WorkflowLeft
        | Entry::Goal(_)
        | Entry::Advice(_)
        | Entry::Undone(_)
        | Entry::CarriedOver(_) => {}
    }
    entry
}

/// Whether the model has to be able to read all of it later: it opened a skill, or the next step of a workflow.
pub(super) fn gives_instructions(outcome: &ToolOutcome) -> bool {
    let ended_step = |fact: &Fact| matches!(fact, Fact::WorkflowStepEnded(_));
    skill_opened_by(outcome).is_some() || outcome.facts().iter().any(ended_step)
}

/// What a tool said.
pub(in crate::context) fn text_of(outcome: &ToolOutcome) -> &str {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => "It was stopped.",
    }
}
