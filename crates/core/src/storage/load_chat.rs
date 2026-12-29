//! Reads the parts of a saved chat.

use rusqlite::{OptionalExtension, Transaction};
use uuid::Uuid;

use super::{
    conversations::id,
    database::{damaged, from_json, problem, time_in},
};
use crate::{
    context::{compaction::Compaction, conversation::AppSettings},
    protocol::{ConversationId, EntryNumber, RunId, SavedEntry, StoreError},
};

pub(super) fn entries_of(
    db: &Transaction<'_>,
    chat: ConversationId,
) -> Result<Vec<SavedEntry>, StoreError> {
    let sql =
        "SELECT number, at, run, format, data FROM entries WHERE conversation = ?1 ORDER BY number";
    let rows = rows(db, sql, [id(chat)], |row| {
        let (number, at, run): (i64, String, Option<String>) =
            (row.get(0)?, row.get(1)?, row.get(2)?);
        let (format, data): (u32, String) = (row.get(3)?, row.get(4)?);
        Ok((number, at, run, format, data))
    })?;
    let entry = |(number, at, run, format, data): (i64, String, Option<String>, u32, String)| {
        let run = run.map(|run| Uuid::parse_str(&run)).transpose();
        Ok(SavedEntry {
            number: EntryNumber(number.unsigned_abs()),
            at: time_in(&at)?,
            run: run.map_err(damaged)?.map(RunId),
            entry: from_json(format, &data)?,
        })
    };
    rows.into_iter().map(entry).collect()
}

pub(super) fn pins_of(
    db: &Transaction<'_>,
    chat: ConversationId,
) -> Result<Vec<EntryNumber>, StoreError> {
    let sql = "SELECT entry FROM pins WHERE conversation = ?1 ORDER BY entry";
    let pins = rows(db, sql, [id(chat)], |row| row.get::<_, i64>(0))?;
    let numbers = pins
        .into_iter()
        .map(|entry| EntryNumber(entry.unsigned_abs()));
    Ok(numbers.collect())
}

pub(super) fn compactions_of(
    db: &Transaction<'_>,
    chat: ConversationId,
) -> Result<Vec<Compaction>, StoreError> {
    let sql = "SELECT format, data FROM compactions WHERE conversation = ?1 ORDER BY id";
    let rows = rows(db, sql, [id(chat)], |row| {
        Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
    })?;
    let read = |(format, data): (u32, String)| from_json(format, &data);
    rows.into_iter().map(read).collect()
}

pub(super) fn settings_of(
    db: &Transaction<'_>,
    chat: ConversationId,
) -> Result<Option<AppSettings>, StoreError> {
    let sql = "SELECT app_settings FROM chats WHERE conversation = ?1";
    let found = db.query_row(sql, [id(chat)], |row| row.get::<_, Option<String>>(0));
    let text = found.optional().map_err(problem)?.flatten();
    text.map(|text| {
        serde_json::from_str(&text)
            .map(AppSettings)
            .map_err(damaged)
    })
    .transpose()
}

/// Every row a query finds.
pub(super) fn rows<T>(
    db: &Transaction<'_>,
    sql: &str,
    values: impl rusqlite::Params,
    read: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, StoreError> {
    let mut query = db.prepare(sql).map_err(problem)?;
    let found = query.query_map(values, read).map_err(problem)?;
    found.collect::<Result<_, _>>().map_err(problem)
}
