//! How chats, runs and leases are kept.

mod chats;
mod deleting;
mod file;
mod old_chats;
mod runs;

use uuid::Uuid;

use crate::{
    context::conversation::{ChatKind, ConversationStore},
    protocol::{ConversationId, Entry, EntryNumber, MessagePart, RunId, SavedEntry, UserMessage},
    storage::Database,
};

const CHAT: ConversationId = ConversationId(Uuid::from_u128(1));
const OTHER: ConversationId = ConversationId(Uuid::from_u128(2));
const RUN: RunId = RunId(Uuid::from_u128(3));

fn user(text: &str) -> Entry {
    let parts = vec![MessagePart::Text(text.into())];
    Entry::User(UserMessage { parts })
}

/// Begins a chat of the user with these messages.
async fn talk(db: &Database, chat: ConversationId, texts: &[&str]) -> Vec<SavedEntry> {
    db.begin(chat, ChatKind::User).await.expect("it works");
    let entries = texts.iter().map(|text| user(text)).collect();
    db.add(chat, None, RUN, entries).await.expect("it works")
}

fn number(number: u64) -> Option<EntryNumber> {
    Some(EntryNumber(number))
}
