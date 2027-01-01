//! Keeps the row of a run in `runs` up to date with its events.

use rusqlite::{params, Transaction};

use super::database::{kind_of, problem, text_of};
use crate::protocol::{
    Cost, ModelChoice, ModelRef, RunEvent, StoreError, Timestamp, Tokens, Usage,
};

/// Adds what an event says about the run as a whole. Most say nothing.
///
/// What sub-agents used is in their own rows.
pub(super) fn update_run(
    db: &Transaction<'_>,
    run: &str,
    event: &RunEvent,
    now: Timestamp,
) -> Result<(), StoreError> {
    match event {
        RunEvent::LetIn(pass) => match &pass.models {
            ModelChoice::One(model) => set_model(db, run, model),
            ModelChoice::Auto { .. } => Ok(()),
        },
        RunEvent::ModelPicked(pick) => {
            set_model(db, run, &pick.model)?;
            add_usage(db, run, &pick.usage)
        }
        RunEvent::ModelReplied { usage, .. } => {
            let sql = "UPDATE runs SET model_calls = model_calls + 1 WHERE run = ?1";
            db.execute(sql, [run]).map_err(problem)?;
            add_usage(db, run, usage)
        }
        RunEvent::ToolsAskedModel { usage } => add_usage(db, run, usage),
        RunEvent::Compacted(report) => add_usage(db, run, &report.usage),
        RunEvent::Rejected(_) => end(db, run, "Rejected", now),
        RunEvent::Finished(outcome) => end(db, run, &kind_of(outcome)?, now),
        RunEvent::InputBuilt(_)
        | RunEvent::SmartToolAsked { .. }
        | RunEvent::ToolDecided { .. }
        | RunEvent::ApprovalAnswered { .. }
        | RunEvent::ToolFinished { .. }
        | RunEvent::FinishChecked(_)
        | RunEvent::GoalReviewed(_)
        | RunEvent::MessageRead(_)
        | RunEvent::MessagesReturned(_)
        | RunEvent::AgentStarted { .. }
        | RunEvent::AgentFinished { .. }
        | RunEvent::JobStarted(_)
        | RunEvent::JobFinished(_)
        | RunEvent::Paused
        | RunEvent::Resumed
        | RunEvent::ServerMissing { .. } => Ok(()),
    }
}

fn set_model(db: &Transaction<'_>, run: &str, model: &ModelRef) -> Result<(), StoreError> {
    let name = format!("{}/{}", model.integration.0, model.model.0);
    let done = db.execute("UPDATE runs SET model = ?2 WHERE run = ?1", [run, &name]);
    done.map(drop).map_err(problem)
}

fn add_usage(db: &Transaction<'_>, run: &str, usage: &Usage) -> Result<(), StoreError> {
    let tokens = |tokens: Option<Tokens>| tokens.unwrap_or_default().0 as i64;
    let Cost(cost) = usage.cost.unwrap_or_default();
    let sql = "UPDATE runs SET input_tokens = input_tokens + ?2,
                   cached_tokens = cached_tokens + ?3, output_tokens = output_tokens + ?4,
                   cost_millionths = cost_millionths + ?5
               WHERE run = ?1";
    let (input, cached) = (tokens(usage.input), tokens(usage.cached));
    let values = params![run, input, cached, tokens(usage.output), cost as i64];
    db.execute(sql, values).map(drop).map_err(problem)
}

fn end(db: &Transaction<'_>, run: &str, outcome: &str, now: Timestamp) -> Result<(), StoreError> {
    let sql = "UPDATE runs SET outcome = ?2, ended = ?3 WHERE run = ?1";
    let done = db.execute(sql, [run, outcome, &text_of(now)]);
    done.map(drop).map_err(problem)
}
