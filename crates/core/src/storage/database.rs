//! The database file.

use std::{
    fs::{self, OpenOptions},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior};
use serde::{de::DeserializeOwned, Serialize};
use tokio::task::spawn_blocking;

use crate::protocol::{Clock, FormatVersion, StoreError, Timestamp, CURRENT_FORMAT};

/// Counts the changes of `tables.sql`. Raise it with every change, and change older files in `prepare`.
const TABLES: u32 = 2;

/// How long to wait when another window writes.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// The chats, runs and leases of one project. Several windows may have the same file open.
#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
    clock: Arc<dyn Clock>,
}

impl Database {
    /// Opens the file, and creates it when it is not there. Git ignores its folder, and only the user can read it.
    pub fn open(file: &Path, clock: Arc<dyn Clock>) -> Result<Self, StoreError> {
        create(file).map_err(|error| StoreError::Unavailable(error.to_string()))?;
        Self::with(Connection::open(file).map_err(problem)?, clock)
    }

    /// Is gone when it is dropped.
    #[cfg(test)]
    pub fn in_memory(clock: Arc<dyn Clock>) -> Result<Self, StoreError> {
        Self::with(Connection::open_in_memory().map_err(problem)?, clock)
    }

    fn with(mut connection: Connection, clock: Arc<dyn Clock>) -> Result<Self, StoreError> {
        prepare(&mut connection)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
            clock,
        })
    }

    /// Does work that happens completely or not at all. It gets the current time.
    ///
    /// It is finished even when the caller stops waiting for it.
    pub(super) async fn transaction<T, E>(
        &self,
        work: impl FnOnce(&Transaction<'_>, Timestamp) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<StoreError> + Send + 'static,
    {
        let now = self.now();
        self.blocking(move |connection| {
            let begun = connection.transaction_with_behavior(TransactionBehavior::Immediate);
            let transaction = begun.map_err(problem)?;
            let result = work(&transaction, now)?;
            transaction.commit().map_err(problem)?;
            Ok(result)
        })
        .await
    }

    /// Gives the space of deleted rows back to the disk. When another window is reading, that happens later.
    pub(super) async fn shrink(&self) -> Result<(), StoreError> {
        self.blocking(|connection| {
            let mut vacuum = connection
                .prepare("PRAGMA incremental_vacuum")
                .map_err(problem)?;
            let mut pages = vacuum.query([]).map_err(problem)?;
            // Each step frees one page.
            while pages.next().map_err(problem)?.is_some() {}
            drop(pages);
            let checkpoint = "PRAGMA wal_checkpoint(TRUNCATE)";
            let done = connection.query_row(checkpoint, [], |_| Ok(()));
            done.map_err(problem)
        })
        .await
    }

    async fn blocking<T, E>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T, E> + Send + 'static,
    ) -> Result<T, E>
    where
        T: Send + 'static,
        E: From<StoreError> + Send + 'static,
    {
        let connection = self.connection.clone();
        let done = spawn_blocking(move || {
            // A panic rolls its transaction back, so the connection can still be used.
            work(&mut connection.lock().unwrap_or_else(PoisonError::into_inner))
        });
        done.await
            .unwrap_or_else(|error| Err(StoreError::Unavailable(error.to_string()).into()))
    }

    /// The time in the precision that is saved, so that it is the same after loading.
    fn now(&self) -> Timestamp {
        let now = self.clock.now();
        DateTime::from_timestamp_micros(now.timestamp_micros()).unwrap_or(now)
    }
}

fn create(file: &Path) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
        let ignore = folder.join(".gitignore");
        if !ignore.exists() {
            fs::write(ignore, "*\n")?;
        }
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file).map(drop)
}

/// Sets the connection up and creates the tables in a new file.
fn prepare(connection: &mut Connection) -> Result<(), StoreError> {
    connection.busy_timeout(LONGEST_WAIT).map_err(problem)?;
    let settings = "PRAGMA auto_vacuum = INCREMENTAL; PRAGMA journal_mode = WAL;
                    PRAGMA synchronous = FULL; PRAGMA secure_delete = ON;";
    connection.execute_batch(settings).map_err(problem)?;
    let begun = connection.transaction_with_behavior(TransactionBehavior::Immediate);
    let transaction = begun.map_err(problem)?;
    let version = transaction.query_row("PRAGMA user_version", [], |row| row.get(0));
    match version.map_err(problem)? {
        0 => {
            let tables = include_str!("tables.sql");
            transaction.execute_batch(tables).map_err(problem)?;
            let version = transaction.pragma_update(None, "user_version", TABLES);
            version.map_err(problem)?;
        }
        1 => {
            transaction
                .execute_batch(
                    "ALTER TABLE chats ADD COLUMN list_pinned INTEGER NOT NULL DEFAULT 0",
                )
                .map_err(problem)?;
            transaction
                .pragma_update(None, "user_version", TABLES)
                .map_err(problem)?;
        }
        TABLES => {}
        _ => return Err(StoreError::NewerFormat),
    }
    transaction.commit().map_err(problem)
}

pub(super) fn problem(error: rusqlite::Error) -> StoreError {
    match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => {
            StoreError::Damaged(error.to_string())
        }
        _ => StoreError::Unavailable(error.to_string()),
    }
}

/// A time as it is saved.
pub(super) fn text_of(time: Timestamp) -> String {
    time.to_rfc3339_opts(SecondsFormat::Micros, true)
}

pub(super) fn time_in(text: &str) -> Result<Timestamp, StoreError> {
    let time = DateTime::parse_from_rfc3339(text);
    Ok(time.map_err(damaged)?.with_timezone(&Utc))
}

pub(super) fn damaged(error: impl std::fmt::Display) -> StoreError {
    StoreError::Damaged(error.to_string())
}

pub(super) fn to_json(value: &impl Serialize) -> Result<String, StoreError> {
    serde_json::to_string(value).map_err(damaged)
}

/// Reads what was saved in a format. There is only one so far; convert older ones here.
pub(super) fn from_json<T: DeserializeOwned>(format: u32, json: &str) -> Result<T, StoreError> {
    if FormatVersion(format) > CURRENT_FORMAT {
        return Err(StoreError::NewerFormat);
    }
    serde_json::from_str(json).map_err(damaged)
}

/// The name of an enum's variant, for the `kind` columns.
pub(super) fn kind_of(value: &impl Serialize) -> Result<String, StoreError> {
    let json = serde_json::to_value(value).map_err(damaged)?;
    let name = json.as_str();
    let name = name.or_else(|| Some(json.as_object()?.keys().next()?));
    name.map(str::to_owned)
        .ok_or_else(|| damaged(format!("{json} has no kind")))
}
