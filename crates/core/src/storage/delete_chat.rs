//! Deletes a whole chat.

use async_trait::async_trait;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use super::{
    conversations::id,
    database::{damaged, problem, text_of},
    Database,
};
use crate::{
    protocol::{ConversationId, RunId},
    session::{ChatRemover, DeleteError},
};

/// The chat, and the chats of its sub-agents and of theirs.
const FAMILY: &str = "WITH RECURSIVE family (chat) AS (
    SELECT ?1 UNION SELECT conversation FROM chats JOIN family ON parent = chat)";

#[async_trait]
impl ChatRemover for Database {
    async fn delete(&self, conversation: ConversationId) -> Result<(), DeleteError> {
        self.transaction(move |db, now| {
            let chat = id(conversation);
            let sql = format!(
                "{FAMILY} SELECT run FROM leases JOIN family ON conversation = chat WHERE expires > ?2"
            );
            let used = db.query_row(&sql, params![chat, text_of(now)], |row| {
                row.get::<_, String>(0)
            });
            if let Some(by) = used.optional().map_err(problem)? {
                let by = RunId(Uuid::parse_str(&by).map_err(damaged)?);
                return Err(DeleteError::InUse { by });
            }
            let noted = format!(
                "{FAMILY} INSERT INTO deleted_chats (conversation, at)
                 SELECT conversation, ?2 FROM chats JOIN family ON conversation = chat"
            );
            db.execute(&noted, params![chat, text_of(now)])
                .map_err(problem)?;
            let runs = "run IN (SELECT run FROM runs WHERE conversation IN family)";
            // `chats` is last, because it says who belongs to the family.
            for (table, which) in [
                ("events", runs),
                ("runs", "conversation IN family"),
                ("entries", "conversation IN family"),
                ("compactions", "conversation IN family"),
                ("pins", "conversation IN family"),
                ("leases", "conversation IN family"),
                ("chats", "conversation IN family"),
            ] {
                let sql = format!("{FAMILY} DELETE FROM {table} WHERE {which}");
                db.execute(&sql, [&chat]).map_err(problem)?;
            }
            Ok(())
        })
        .await?;
        Ok(self.shrink().await?)
    }
}
