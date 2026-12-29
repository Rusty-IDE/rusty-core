//! Chats saved before this core existed.

use async_trait::async_trait;

use super::{AppSettings, ChatSummary};
use crate::protocol::{ConversationId, Entry, StoreError, Timestamp};

/// Finds and converts old chats. Temporary: it goes when nobody has old chats any more.
///
/// Every implementation must:
/// - never change an old file, and delete one only through `delete`;
/// - give a chat the same id every time, so it is converted only once;
/// - leave out what it cannot read of a chat rather than fail, but report a chat it cannot read at all.
///
/// Implementation: [`IdeChats`](crate::storage::IdeChats).
#[async_trait]
pub trait OldChats: Send + Sync {
    /// The old chats, for the list. One that was converted is listed too; the caller shows it once.
    async fn list(&self) -> Result<Vec<ChatSummary>, StoreError>;

    /// One chat, converted. `None` when it is not an old chat.
    async fn convert(&self, conversation: ConversationId) -> Result<Option<OldChat>, StoreError>;

    /// Deletes the file of a chat the user deleted, converted or not. Does nothing when there is none.
    async fn delete(&self, conversation: ConversationId) -> Result<(), StoreError>;
}

/// An old chat in the new form.
///
/// It holds the user's messages, the answers and the task list, as `Entry::CarriedOver`. Old tool results cannot
/// come along, because only a log for people was saved. That log stays in the old file, until the chat is deleted.
#[derive(Debug, Clone, PartialEq)]
pub struct OldChat {
    /// The messages, oldest first.
    pub entries: Vec<OldEntry>,
    /// The app's settings that were in the file.
    pub app_settings: Option<AppSettings>,
}

/// One message of an old chat.
#[derive(Debug, Clone, PartialEq)]
pub struct OldEntry {
    /// When it was written.
    pub at: Timestamp,
    /// The message.
    pub entry: Entry,
    /// Whether the user had pinned it.
    pub pinned: bool,
}
