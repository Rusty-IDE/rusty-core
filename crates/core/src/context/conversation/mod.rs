//! The conversation, complete and in order. Only the context adds to it.
//!
//! Everything else about a chat, such as its task list, is worked out from these entries. There is then no second
//! copy that could disagree.

mod chat_skills;
mod conversation_store;
mod old_chats;
mod old_copies;
mod old_pictures;
mod repeats;
mod shown;
mod step_ends;
mod undone;
mod visible;

pub(super) use chat_skills::skill_opened_by;
pub use chat_skills::ChatSkills;
pub use conversation_store::{
    AppSettings, ChatKind, ChatPin, ChatSummary, ConversationStore, Pin, StoredConversation,
};
pub use old_chats::{OldChat, OldChats, OldEntry};
pub(super) use shown::{shown, text_of};
pub(crate) use step_ends::after_point;
pub(super) use step_ends::{ends_step, last_result_beside};
pub(crate) use undone::is_undone;
pub use undone::undone;
pub(super) use visible::{Seen, View};
