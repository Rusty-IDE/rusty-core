//! A reply that is still arriving.

use crate::{
    models::Ending,
    protocol::{Reply, ReplyEvent, ReplyPart, StopReason, Usage},
};

/// Puts a reply together from its events. This is why a [`Reply`] always holds what its events showed, with every
/// provider.
#[derive(Default)]
pub struct Draft {
    parts: Vec<ReplyPart>,
    usage: Usage,
}

impl Draft {
    /// Adds what an event shows.
    pub fn add(&mut self, event: &ReplyEvent) {
        match event {
            ReplyEvent::Text(more) => match self.parts.last_mut() {
                Some(ReplyPart::Text(text)) => text.push_str(more),
                _ => self.parts.push(ReplyPart::Text(more.clone())),
            },
            ReplyEvent::Thinking(more) => match self.parts.last_mut() {
                Some(ReplyPart::Thinking(text)) => text.push_str(more),
                _ => self.parts.push(ReplyPart::Thinking(more.clone())),
            },
            ReplyEvent::ToolCallReady(call) => self.parts.push(ReplyPart::ToolCall(call.clone())),
            ReplyEvent::Usage(usage) => self.usage = usage.clone(),
            ReplyEvent::ToolCallStarted { .. }
            | ReplyEvent::ToolCallArguments { .. }
            | ReplyEvent::Restarted { .. } => {}
        }
    }

    /// The complete reply.
    pub fn finish(self, ending: Ending) -> Reply {
        Reply {
            parts: self.parts,
            stop: ending.stop,
            usage: self.usage,
            keep: ending.keep,
        }
    }

    /// What had arrived when the user stopped it, or `None` when that is nothing. Its tool calls are left out, because
    /// none of them will run.
    pub fn stopped(mut self) -> Option<Reply> {
        let is_call = |part: &ReplyPart| matches!(part, ReplyPart::ToolCall(_));
        self.parts.retain(|part| !is_call(part));
        if self.parts.is_empty() {
            return None;
        }
        Some(self.finish(Ending {
            stop: StopReason::Stopped,
            keep: None,
        }))
    }
}
