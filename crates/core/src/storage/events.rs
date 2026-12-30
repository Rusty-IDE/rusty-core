//! Keeps what happened in each run.

use async_trait::async_trait;
use rusqlite::{params, OptionalExtension, Transaction};

use super::{
    database::{from_json, kind_of, problem, text_of, time_in, to_json},
    load_chat::rows,
    run_list::runs,
    run_summary::update_run,
    Database,
};
use crate::protocol::{
    EventStore, RunEvent, RunId, RunSummary, SavedEvent, Sequence, StoreError, Timestamp,
    CURRENT_FORMAT,
};

#[async_trait]
impl EventStore for Database {
    async fn append(&self, run: RunId, event: &RunEvent) -> Result<SavedEvent, StoreError> {
        let event = event.clone();
        self.transaction(move |db, now| {
            let run = run.0.to_string();
            begin_run(db, &run, now)?;
            let sql = "INSERT INTO events (run, sequence, at, format, kind, data)
                       SELECT ?1, coalesce(max(sequence), 0) + 1, ?2, ?3, ?4, ?5 FROM events WHERE run = ?1
                       RETURNING sequence";
            let values = params![
                run,
                text_of(now),
                CURRENT_FORMAT.0,
                kind_of(&event)?,
                to_json(&event)?
            ];
            let sequence = db.query_row(sql, values, |row| row.get::<_, i64>(0));
            let sequence = Sequence(sequence.map_err(problem)?.unsigned_abs());
            update_run(db, &run, &event, now)?;
            Ok(SavedEvent {
                sequence,
                at: now,
                event,
            })
        })
        .await
    }

    async fn read(&self, run: RunId, after: Sequence) -> Result<Vec<SavedEvent>, StoreError> {
        self.transaction(move |db, _| {
            let sql = "SELECT sequence, at, format, data FROM events
                       WHERE run = ?1 AND sequence > ?2 ORDER BY sequence";
            let found = rows(db, sql, params![run.0.to_string(), after.0 as i64], |row| {
                let (sequence, at): (i64, String) = (row.get(0)?, row.get(1)?);
                let (format, data): (u32, String) = (row.get(2)?, row.get(3)?);
                Ok((sequence, at, format, data))
            })?;
            let event = |(sequence, at, format, data): (i64, String, u32, String)| {
                Ok(SavedEvent {
                    sequence: Sequence(sequence.unsigned_abs()),
                    at: time_in(&at)?,
                    event: from_json(format, &data)?,
                })
            };
            found.into_iter().map(event).collect()
        })
        .await
    }

    async fn runs(&self) -> Result<Vec<RunSummary>, StoreError> {
        self.transaction(|db, _| runs(db)).await
    }
}

/// Adds the run with its first event. Its lease says which chat it belongs to. Refuses a run that is over.
fn begin_run(db: &Transaction<'_>, run: &str, now: Timestamp) -> Result<(), StoreError> {
    let sql = "INSERT OR IGNORE INTO runs (run, conversation, started)
               SELECT run, conversation, ?2 FROM leases WHERE run = ?1";
    db.execute(sql, [run, &text_of(now)]).map_err(problem)?;
    let sql = "SELECT ended IS NOT NULL FROM runs WHERE run = ?1";
    let ended = db.query_row(sql, [run], |row| row.get::<_, bool>(0));
    let refused = match ended.optional().map_err(problem)? {
        Some(false) => return Ok(()),
        Some(true) => "the run is over",
        None => "the run has no lease",
    };
    Err(StoreError::Unavailable(refused.into()))
}
