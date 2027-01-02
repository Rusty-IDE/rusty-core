//! Keeps conversations.

use async_trait::async_trait;
use rusqlite::{params, Transaction};
use uuid::Uuid;

use super::{
    database::{damaged, kind_of, problem, text_of, time_in, to_json},
    load_chat::{compactions_of, entries_of, pins_of, rows, settings_of},
    Database,
};
use crate::{
    context::{
        compaction::Compaction,
        conversation::{
            AppSettings, ChatKind, ChatPin, ChatSummary, ConversationStore, OldChat, Pin,
            StoredConversation,
        },
    },
    protocol::{
        ConversationId, Entry, EntryNumber, MessagePart, RunId, SavedEntry, StoreError,
        CURRENT_FORMAT,
    },
};

/// How many characters of the first message are the title of a chat.
const TITLE: usize = 80;

#[async_trait]
impl ConversationStore for Database {
    async fn begin(&self, conversation: ConversationId, kind: ChatKind) -> Result<(), StoreError> {
        self.transaction(move |db, _| begin(db, conversation, kind).map(drop))
            .await
    }

    async fn load(&self, conversation: ConversationId) -> Result<StoredConversation, StoreError> {
        self.transaction(move |db, _| {
            Ok(StoredConversation {
                entries: entries_of(db, conversation)?,
                pinned: pins_of(db, conversation)?,
                compactions: compactions_of(db, conversation)?,
                app_settings: settings_of(db, conversation)?,
            })
        })
        .await
    }

    async fn add(
        &self,
        conversation: ConversationId,
        after: Option<EntryNumber>,
        run: RunId,
        entries: Vec<Entry>,
    ) -> Result<Vec<SavedEntry>, StoreError> {
        self.transaction(move |db, now| {
            let last = "SELECT max(number) FROM entries WHERE conversation = ?1";
            let last = db.query_row(last, [id(conversation)], |row| row.get::<_, Option<i64>>(0));
            if last.map_err(problem)? != after.map(|after| after.0 as i64) {
                return Err(StoreError::OutOfDate);
            }
            let first = after.map_or(1, |after| after.0 + 1);
            let mut saved = Vec::new();
            for (number, entry) in (first..).zip(entries) {
                saved.push(SavedEntry {
                    number: EntryNumber(number),
                    at: now,
                    run: Some(run),
                    entry,
                });
            }
            insert(db, conversation, &saved)?;
            Ok(saved)
        })
        .await
    }

    async fn compact(
        &self,
        conversation: ConversationId,
        compaction: Compaction,
    ) -> Result<(), StoreError> {
        self.transaction(move |db, now| {
            let values = params![
                id(conversation),
                text_of(now),
                CURRENT_FORMAT.0,
                to_json(&compaction)?
            ];
            let sql =
                "INSERT INTO compactions (conversation, at, format, data) VALUES (?1, ?2, ?3, ?4)";
            db.execute(sql, values).map(drop).map_err(problem)
        })
        .await
    }

    async fn set_pin(
        &self,
        conversation: ConversationId,
        entry: EntryNumber,
        pin: Pin,
    ) -> Result<(), StoreError> {
        let sql = match pin {
            Pin::Pinned => "INSERT OR IGNORE INTO pins (conversation, entry) VALUES (?1, ?2)",
            Pin::NotPinned => "DELETE FROM pins WHERE conversation = ?1 AND entry = ?2",
        };
        self.transaction(move |db, _| {
            let done = db.execute(sql, params![id(conversation), entry.0 as i64]);
            done.map(drop).map_err(problem)
        })
        .await
    }

    async fn pinned(&self, conversation: ConversationId) -> Result<Vec<EntryNumber>, StoreError> {
        self.transaction(move |db, _| pins_of(db, conversation))
            .await
    }

    async fn set_app_settings(
        &self,
        conversation: ConversationId,
        settings: AppSettings,
    ) -> Result<(), StoreError> {
        self.transaction(move |db, _| set_settings(db, conversation, &settings))
            .await
    }

    async fn import(&self, conversation: ConversationId, chat: OldChat) -> Result<(), StoreError> {
        self.transaction(move |db, _| {
            if !begin(db, conversation, ChatKind::User)? {
                return Ok(());
            }
            if let Some(settings) = &chat.app_settings {
                set_settings(db, conversation, settings)?;
            }
            for (number, old) in (1..).zip(chat.entries) {
                let saved = SavedEntry {
                    number: EntryNumber(number),
                    at: old.at,
                    run: None,
                    entry: old.entry,
                };
                insert(db, conversation, &[saved])?;
                if old.pinned {
                    let pin = "INSERT INTO pins (conversation, entry) VALUES (?1, ?2)";
                    let values = params![id(conversation), number as i64];
                    db.execute(pin, values).map_err(problem)?;
                }
            }
            Ok(())
        })
        .await
    }

    async fn set_chat_pinned(
        &self,
        conversation: ConversationId,
        pin: ChatPin,
    ) -> Result<(), StoreError> {
        let pinned = pin == ChatPin::Pinned;
        self.transaction(move |db, _| {
            let changed = db.execute("UPDATE chats SET list_pinned = ?2 WHERE conversation = ?1 AND parent IS NULL AND messages > 0", params![id(conversation), pinned]).map_err(problem)?;
            if changed == 0 {
                return Err(StoreError::Unavailable("the chat is not saved".into()));
            }
            Ok(())
        }).await
    }

    async fn list(&self) -> Result<Vec<ChatSummary>, StoreError> {
        self.transaction(|db, _| {
            let sql = "SELECT conversation, title, last_used, messages, list_pinned FROM chats
                       WHERE parent IS NULL AND messages > 0 ORDER BY list_pinned DESC, last_used DESC";
            rows(db, sql, [], |row| {
                let (chat, title): (String, _) = (row.get(0)?, row.get(1)?);
                let (last_used, messages): (String, i64) = (row.get(2)?, row.get(3)?);
                let pinned: bool = row.get(4)?;
                Ok((chat, title, last_used, messages, pinned))
            })?
            .into_iter()
            .map(|(chat, title, last_used, messages, pinned)| {
                Ok(ChatSummary {
                    conversation: ConversationId(Uuid::parse_str(&chat).map_err(damaged)?),
                    title,
                    last_used: time_in(&last_used)?,
                    messages: messages.unsigned_abs(),
                    pinned,
                })
            })
            .collect()
        })
        .await
    }
}

pub(super) fn id(conversation: ConversationId) -> String {
    conversation.0.to_string()
}

/// Whether the chat is new.
fn begin(db: &Transaction<'_>, chat: ConversationId, kind: ChatKind) -> Result<bool, StoreError> {
    let parent = match kind {
        ChatKind::User => None,
        ChatKind::SubAgentOf(parent) => Some(id(parent)),
    };
    let sql = "INSERT OR IGNORE INTO chats (conversation, parent) VALUES (?1, ?2)";
    let added = db.execute(sql, params![id(chat), parent]);
    Ok(added.map_err(problem)? == 1)
}

fn insert(
    db: &Transaction<'_>,
    chat: ConversationId,
    new: &[SavedEntry],
) -> Result<(), StoreError> {
    for saved in new {
        let sql = "INSERT INTO entries (conversation, number, at, run, format, kind, data)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
        let values = params![
            id(chat),
            saved.number.0 as i64,
            text_of(saved.at),
            saved.run.map(|run| run.0.to_string()),
            CURRENT_FORMAT.0,
            kind_of(&saved.entry)?,
            to_json(&saved.entry)?
        ];
        db.execute(sql, values).map_err(problem)?;
        let title = title_in(&saved.entry);
        let sql =
            "UPDATE chats SET last_used = ?2, title = coalesce(title, ?3), messages = messages + ?4
                   WHERE conversation = ?1";
        let values = params![id(chat), text_of(saved.at), title, title.is_some()];
        if db.execute(sql, values).map_err(problem)? == 0 {
            return Err(StoreError::Unavailable("the chat was never begun".into()));
        }
    }
    Ok(())
}

/// The title a message would give its chat: its first part, because an app can add more, such as where the user is. `None` when it is
/// not a message of the user.
fn title_in(entry: &Entry) -> Option<String> {
    let Entry::User(message) = entry else {
        return None;
    };
    let MessagePart::Text(text) = message.parts.first()?;
    Some(text.chars().take(TITLE).collect())
}

fn set_settings(
    db: &Transaction<'_>,
    chat: ConversationId,
    settings: &AppSettings,
) -> Result<(), StoreError> {
    let sql = "UPDATE chats SET app_settings = ?2 WHERE conversation = ?1";
    let done = db.execute(sql, params![id(chat), to_json(&settings.0)?]);
    done.map(drop).map_err(problem)
}
