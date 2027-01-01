//! Keeps the full output of commands, and the full text of web pages and of answers of MCP servers, when it was shortened.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use crate::protocol::ConversationId;

/// How much is kept for all chats together. In four months of chats, all shortened outputs were 5 MB.
const ROOM: usize = 100 * 1024 * 1024;

/// How much of a long text the model reads at once, in bytes. That is about 5,000 tokens.
const SHOWN: usize = 16_000;

/// The full outputs of all chats, until the app closes. The front door has the only one.
///
/// They are in memory and never on disk, so closing the app leaves nothing behind. When there is no room, the oldest
/// go first.
pub struct KeptOutputs {
    room: usize,
    outputs: Mutex<Outputs>,
}

#[derive(Default)]
struct Outputs {
    last_number: u32,
    bytes: usize,
    /// The oldest first.
    kept: VecDeque<KeptOutput>,
}

/// The full output of one command, the text of one page, or one answer of an MCP server.
#[derive(Clone)]
pub(in super::super) struct KeptOutput {
    conversation: ConversationId,
    number: u32,
    /// The command, the address of the page or the tool, for the model.
    pub origin: String,
    /// Everything it printed or says, as a person sees it.
    pub text: Arc<str>,
}

impl Default for KeptOutputs {
    fn default() -> Self {
        Self::with_room(ROOM)
    }
}

impl KeptOutputs {
    /// Keeps at most this many bytes, but always the newest output.
    pub(super) fn with_room(room: usize) -> Self {
        Self {
            room,
            outputs: Mutex::default(),
        }
    }

    /// Keeps an output of a chat and returns its number.
    pub(crate) fn keep(&self, conversation: ConversationId, origin: String, text: &str) -> u32 {
        let mut outputs = self.outputs.lock().unwrap_or_else(PoisonError::into_inner);
        outputs.last_number += 1;
        outputs.bytes += text.len();
        let number = outputs.last_number;
        outputs.kept.push_back(KeptOutput {
            conversation,
            number,
            origin,
            text: text.into(),
        });
        while outputs.bytes > self.room && outputs.kept.len() > 1 {
            let oldest = outputs.kept.pop_front();
            outputs.bytes -= oldest.map_or(0, |oldest| oldest.text.len());
        }
        number
    }

    /// A text as the model reads it: all of it, or the beginning and how to read the rest, which is then kept.
    pub(crate) fn beginning(
        &self,
        conversation: ConversationId,
        origin: &str,
        text: &str,
    ) -> String {
        let start = whole_lines(text);
        let mut shown = start.trim_end().to_owned();
        if start.len() < text.len() {
            let number = self.keep(conversation, origin.into(), text);
            shown += &format!(
                "\n[These are the first {} of {} lines. read_output {number} has all of it, and can find words in it.]",
                start.lines().count(),
                text.lines().count()
            );
        }
        shown
    }

    /// The output with this number. Another chat's is not found.
    pub(in super::super) fn get(
        &self,
        conversation: ConversationId,
        number: u32,
    ) -> Option<KeptOutput> {
        let outputs = self.outputs.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted =
            |kept: &&KeptOutput| kept.number == number && kept.conversation == conversation;
        outputs.kept.iter().find(wanted).cloned()
    }
}

/// As many whole lines as fit. A text of one endless line is cut in the middle.
fn whole_lines(text: &str) -> &str {
    if text.len() <= SHOWN {
        return text;
    }
    let mut end = SHOWN;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let start = &text[..end];
    let line = start.rfind('\n').filter(|line| *line > SHOWN / 2);
    line.map_or(start, |line| &text[..=line])
}
