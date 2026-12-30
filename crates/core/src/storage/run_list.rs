//! Lists the runs.

use std::collections::HashMap;

use rusqlite::{Row, Transaction};
use uuid::Uuid;

use super::{
    database::{damaged, from_json, time_in},
    load_chat::rows,
};
use crate::protocol::{ConversationId, Cost, Entry, RunId, RunSummary, StoreError, Tokens, Usage};

pub(super) fn runs(db: &Transaction<'_>) -> Result<Vec<RunSummary>, StoreError> {
    let sql = "SELECT run, runs.conversation, parent, model, started, ended, outcome, model_calls,
                      input_tokens, cached_tokens, output_tokens, cost_millionths
               FROM runs LEFT JOIN chats USING (conversation) ORDER BY started DESC, runs.rowid DESC";
    let (mut tasks, tool_calls) = (tasks(db)?, tool_calls(db)?);
    let found = rows(db, sql, [], SavedRun::read)?.into_iter();
    let run = found.map(|saved| {
        let task = tasks.remove(&saved.run).unwrap_or_default();
        let tool_calls = tool_calls.get(&saved.run).copied().unwrap_or_default();
        saved.summary(task, tool_calls)
    });
    run.collect()
}

/// A row of the table `runs`, with the chat that started its chat.
struct SavedRun {
    run: String,
    conversation: String,
    parent: Option<String>,
    model: Option<String>,
    started: String,
    ended: Option<String>,
    outcome: Option<String>,
    model_calls: i64,
    /// Input, cached input, output, and the cost.
    used: [i64; 4],
}

impl SavedRun {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            run: row.get(0)?,
            conversation: row.get(1)?,
            parent: row.get(2)?,
            model: row.get(3)?,
            started: row.get(4)?,
            ended: row.get(5)?,
            outcome: row.get(6)?,
            model_calls: row.get(7)?,
            used: [row.get(8)?, row.get(9)?, row.get(10)?, row.get(11)?],
        })
    }

    fn summary(self, task: String, tool_calls: u64) -> Result<RunSummary, StoreError> {
        let id = |text: &str| Uuid::parse_str(text).map_err(damaged);
        let [input, cached, output, cost] = self.used.map(i64::unsigned_abs);
        let tokens = |tokens| Some(Tokens(tokens));
        Ok(RunSummary {
            run: RunId(id(&self.run)?),
            conversation: ConversationId(id(&self.conversation)?),
            parent: self
                .parent
                .as_deref()
                .map(id)
                .transpose()?
                .map(ConversationId),
            task,
            model: self.model,
            started: time_in(&self.started)?,
            ended: self.ended.as_deref().map(time_in).transpose()?,
            outcome: self.outcome,
            model_calls: self.model_calls.unsigned_abs(),
            tool_calls,
            usage: Usage {
                input: tokens(input),
                cached: tokens(cached),
                output: tokens(output),
                thinking: None,
                cost: (cost > 0).then_some(Cost(cost)),
            },
        })
    }
}

/// The first message of each run.
fn tasks(db: &Transaction<'_>) -> Result<HashMap<String, String>, StoreError> {
    // SQLite takes the other columns from the row with the smallest `id`.
    let sql = "SELECT run, format, data, min(id) FROM entries
               WHERE kind = 'User' AND run IS NOT NULL GROUP BY run";
    let found = rows(db, sql, [], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let task = |(run, format, data): (String, u32, String)| {
        let Entry::User(message) = from_json(format, &data)? else {
            return Err(damaged("an entry has the wrong kind"));
        };
        Ok((run, message.text()))
    };
    found.into_iter().map(task).collect()
}

fn tool_calls(db: &Transaction<'_>) -> Result<HashMap<String, u64>, StoreError> {
    let sql = "SELECT run, count(*) FROM events WHERE kind = 'ToolFinished' GROUP BY run";
    let found = rows(db, sql, [], |row| {
        Ok((row.get(0)?, row.get::<_, i64>(1)?.unsigned_abs()))
    })?;
    Ok(found.into_iter().collect())
}
