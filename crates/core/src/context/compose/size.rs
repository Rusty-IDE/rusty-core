//! How large an input is.
//!
//! The provider says the exact size of an input with its reply. Only what was added since then is estimated, so the
//! result is close. In 6,500 saved inputs it was within 1% in 95 of 100 cases.
//!
//! Known weakness: a message pinned after it was summarised is not counted until the next reply. The free part of the
//! window makes up for it.

use crate::{
    context::conversation::{text_of, Seen},
    protocol::{
        Entry, EntryNumber, HistoryItem, MessagePart, Reply, ReplyPart, Tokens, ToolArguments,
        ToolSpec,
    },
};

/// Estimates rather too much, because an input that is too long fails: 3.5 bytes for each token, where code and English
/// have about 4.
pub(in crate::context) fn size_of_text(text: &str) -> Tokens {
    Tokens((text.len() as u64 * 2).div_ceil(7))
}

pub(super) fn size_of_tool(tool: &ToolSpec) -> Tokens {
    let text = format!("{}{}{}", tool.name.0, tool.description, tool.arguments);
    size_of_text(&text)
}

/// The size of the history, and of everything before it. `fixed` is the estimate of what comes before.
///
/// `since` is the entry at which the conversation was last shortened. What a provider said before that does not count
/// any more.
pub(in crate::context) fn size_of_history(
    history: &[Seen],
    fixed: Tokens,
    since: Option<EntryNumber>,
) -> Tokens {
    let mut added = 0;
    for seen in history.iter().rev() {
        let measured = match &seen.item {
            HistoryItem::Entry(Entry::Reply(reply)) if Some(seen.number) > since => measured(reply),
            HistoryItem::Entry(_) | HistoryItem::Summary(_) => None,
        };
        if let Some(measured) = measured {
            return Tokens(measured + added);
        }
        added += size_of_item(&seen.item).0;
    }
    Tokens(fixed.0 + added)
}

/// The size of the input a reply answers, and of the reply.
fn measured(reply: &Reply) -> Option<u64> {
    let input = reply.usage.input.filter(|input| input.0 > 0)?;
    Some(input.0 + reply.usage.output.unwrap_or_default().0)
}

/// An estimate.
pub(in crate::context) fn size_of_item(item: &HistoryItem) -> Tokens {
    match item {
        HistoryItem::Summary(text) => size_of_text(text),
        HistoryItem::Entry(entry) => size_of_entry(entry),
    }
}

fn size_of_entry(entry: &Entry) -> Tokens {
    match entry {
        Entry::User(message) => {
            let texts = message
                .parts
                .iter()
                .map(|MessagePart::Text(text)| size_of_text(text));
            Tokens(texts.map(|size| size.0).sum())
        }
        Entry::Reply(reply) => {
            let parts: u64 = reply.parts.iter().map(|part| size_of_part(part).0).sum();
            let kept = reply.keep.as_ref().map(|keep| keep.data.to_string());
            Tokens(parts + size_of_text(&kept.unwrap_or_default()).0)
        }
        Entry::ToolResult { outcome, .. } => {
            let pictures: u64 = outcome.pictures().map(|picture| picture.size().0).sum();
            Tokens(size_of_text(text_of(outcome)).0 + pictures)
        }
        Entry::JobFinished(job) => size_of_text(text_of(&job.outcome)),
        Entry::Advice(note) => size_of_text(&note.text),
        // Shown as advice, so they are never here.
        Entry::SkillChosen(_)
        | Entry::WorkflowStarted(_)
        | Entry::WorkflowLeft
        | Entry::Goal(_)
        | Entry::Undone(_)
        | Entry::CarriedOver(_) => Tokens(0),
    }
}

fn size_of_part(part: &ReplyPart) -> Tokens {
    match part {
        ReplyPart::Text(text) | ReplyPart::Thinking(text) => size_of_text(text),
        ReplyPart::ToolCall(call) => match &call.arguments {
            ToolArguments::Json(json) => size_of_text(&json.to_string()),
            ToolArguments::Broken { text, .. } => size_of_text(text),
        },
    }
}
