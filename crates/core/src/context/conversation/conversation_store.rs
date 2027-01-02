//! Where conversations are kept.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::OldChat;
use crate::{
    context::compaction::Compaction,
    protocol::{ConversationId, Entry, EntryNumber, RunId, SavedEntry, StoreError, Timestamp},
};

/// Keeps conversations.
///
/// Every implementation must:
/// - save each change completely or not at all;
/// - only ever add entries, also after a compaction. Removing a whole chat is the work of
///   [`ChatRemover`](crate::session::ChatRemover);
/// - save the format version with each entry, as [`FormatVersion`](crate::protocol::FormatVersion) says.
///
/// Pins, app settings and compactions do not count as new entries, so a user can pin something without making a running
/// run out of date.
///
/// Implementation: [`Database`](crate::storage::Database).
#[async_trait]
pub trait ConversationStore: Send + Sync {
    /// Creates a conversation. Does nothing when it exists.
    async fn begin(&self, conversation: ConversationId, kind: ChatKind) -> Result<(), StoreError>;

    /// The conversation. An unknown one is empty.
    async fn load(&self, conversation: ConversationId) -> Result<StoredConversation, StoreError>;

    /// Adds entries at the end and returns them as saved.
    ///
    /// `after` is the last entry the caller knows, or `None` for an empty conversation. If there are later ones,
    /// nothing is saved and the answer is `StoreError::OutOfDate`.
    async fn add(
        &self,
        conversation: ConversationId,
        after: Option<EntryNumber>,
        run: RunId,
        entries: Vec<Entry>,
    ) -> Result<Vec<SavedEntry>, StoreError>;

    /// Saves a compaction beside the earlier ones. An earlier one counts again when the work after it is undone.
    async fn compact(
        &self,
        conversation: ConversationId,
        compaction: Compaction,
    ) -> Result<(), StoreError>;

    /// Pins an entry, or removes the pin.
    async fn set_pin(
        &self,
        conversation: ConversationId,
        entry: EntryNumber,
        pin: Pin,
    ) -> Result<(), StoreError>;

    /// The pinned entries, in order. Read for every input, because the user can pin while a run works.
    async fn pinned(&self, conversation: ConversationId) -> Result<Vec<EntryNumber>, StoreError>;

    /// Replaces the app's settings of a chat. The last save wins.
    async fn set_app_settings(
        &self,
        conversation: ConversationId,
        settings: AppSettings,
    ) -> Result<(), StoreError>;

    /// Saves a converted chat, all of it at once. Does nothing when the conversation exists.
    async fn import(&self, conversation: ConversationId, chat: OldChat) -> Result<(), StoreError>;

    /// Sets whether a saved chat is pinned in the list.
    async fn set_chat_pinned(
        &self,
        conversation: ConversationId,
        pin: ChatPin,
    ) -> Result<(), StoreError>;

    /// The user's chats, pinned first, then the one used last first. Chats of sub-agents and chats without a
    /// message are not listed.
    async fn list(&self) -> Result<Vec<ChatSummary>, StoreError>;
}

/// Whether a saved chat is pinned in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatPin {
    /// It stands above the others.
    Pinned,
    /// It stands where it was last used.
    Unpinned,
}

/// Whose conversation it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatKind {
    /// The user's.
    User,
    /// A sub-agent's, started from this conversation. It is deleted together with it.
    SubAgentOf(ConversationId),
}

/// A conversation as it is kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredConversation {
    /// Every entry since the beginning.
    pub entries: Vec<SavedEntry>,
    /// The entries the user pinned, in order.
    pub pinned: Vec<EntryNumber>,
    /// Every compaction, in the order they were made.
    pub compactions: Vec<Compaction>,
    /// The app's settings, if it saved any.
    pub app_settings: Option<AppSettings>,
}

impl StoredConversation {
    /// The number the next entry will get.
    pub fn next_number(&self) -> EntryNumber {
        EntryNumber(self.entries.last().map_or(1, |last| last.number.0 + 1))
    }
}

/// What an app remembers about a chat, such as the chosen model or where a workflow stopped.
///
/// The core saves, converts and deletes it with the chat, but never reads it, so nothing in it can change what a run
/// may do. The app must not put secrets in it, and handles older forms of it itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings(pub serde_json::Value);

/// A chat as shown in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSummary {
    /// The chat.
    pub conversation: ConversationId,
    /// The beginning of the user's first message.
    pub title: String,
    /// When it was last used.
    pub last_used: Timestamp,
    /// How many messages the user sent.
    pub messages: u64,
    /// Whether the chat is pinned in the list.
    pub pinned: bool,
}

/// Whether an entry is pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// The model always sees it word for word, also when the conversation was shortened or the work undone.
    Pinned,
    /// It is treated like any other entry.
    NotPinned,
}
