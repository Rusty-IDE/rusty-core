//! Makes sure only one run uses a conversation.

use async_trait::async_trait;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use super::{
    conversations::id,
    database::{damaged, problem, text_of, time_in},
    load_chat::rows,
    Database,
};
use crate::{
    protocol::{ConversationId, RunId, StoreError},
    session::{Lease, LeaseError, LeaseStore, LEASE_TIME},
};

#[async_trait]
impl LeaseStore for Database {
    async fn take(&self, conversation: ConversationId, run: RunId) -> Result<Lease, LeaseError> {
        self.transaction(move |db, now| {
            let sql = "SELECT run FROM leases WHERE conversation = ?1 AND expires > ?2";
            let used = db.query_row(sql, [id(conversation), text_of(now)], |row| {
                row.get::<_, String>(0)
            });
            if let Some(by) = used.optional().map_err(problem)? {
                let by = RunId(Uuid::parse_str(&by).map_err(damaged)?);
                return Err(LeaseError::InUse { by });
            }
            let lease = Lease {
                conversation,
                run,
                expires: now + LEASE_TIME,
            };
            let (chat, run) = (id(conversation), run.0.to_string());
            let sql =
                "INSERT OR REPLACE INTO leases (conversation, run, expires) VALUES (?1, ?2, ?3)";
            db.execute(sql, [&chat, &run, &text_of(lease.expires)])
                .map_err(problem)?;
            Ok(lease)
        })
        .await
    }

    async fn renew(&self, lease: &Lease) -> Result<Lease, LeaseError> {
        let lease = lease.clone();
        self.transaction(move |db, now| {
            let expires = now + LEASE_TIME;
            let sql = "UPDATE leases SET expires = ?3 WHERE conversation = ?1 AND run = ?2";
            let values = params![
                id(lease.conversation),
                lease.run.0.to_string(),
                text_of(expires)
            ];
            match db.execute(sql, values).map_err(problem)? {
                0 => Err(LeaseError::Lost),
                _ => Ok(Lease { expires, ..lease }),
            }
        })
        .await
    }

    async fn expired(&self) -> Result<Vec<Lease>, LeaseError> {
        let found = self.transaction(|db, now| {
            let sql = "SELECT conversation, run, expires FROM leases WHERE expires <= ?1";
            rows(db, sql, [text_of(now)], |row| {
                Ok([row.get::<_, String>(0)?, row.get(1)?, row.get(2)?])
            })?
            .into_iter()
            .map(|[chat, run, expires]| {
                Ok(Lease {
                    conversation: ConversationId(Uuid::parse_str(&chat).map_err(damaged)?),
                    run: RunId(Uuid::parse_str(&run).map_err(damaged)?),
                    expires: time_in(&expires)?,
                })
            })
            .collect::<Result<_, StoreError>>()
        });
        Ok(found.await?)
    }

    async fn release(&self, lease: Lease) -> Result<(), LeaseError> {
        self.transaction(move |db, _| {
            let sql = "DELETE FROM leases WHERE conversation = ?1 AND run = ?2";
            let done = db.execute(sql, [id(lease.conversation), lease.run.0.to_string()]);
            Ok(done.map(drop).map_err(problem)?)
        })
        .await
    }
}
