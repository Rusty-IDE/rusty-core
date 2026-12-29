//! Step 1: get everything ready for the model.

use crate::{
    protocol::{
        ContextError, Entry, InputRequest, JobResult, Reason, ReplySettings, RunEvent, RunOutcome,
        RunScope,
    },
    run::{
        limits::{is_last_turn, reached},
        next::{Next, NotSaved},
        progress::RunState,
        Parts,
    },
};

/// Checks the limits, adds what waited in the inbox, and gets the input. The context may shorten the conversation first,
/// and the run waits for that.
///
/// Next: ask the model, or finish when a limit is reached or there is no input.
pub(in crate::run) async fn prepare_turn(
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    if let Some(limit) = reached(&state.pass.limits, &state.used, parts.clock.now()) {
        return Ok(Next::Finish(RunOutcome::LimitReached(limit)));
    }
    add_messages(state, parts, scope).await?;
    let tools = parts.tools.specs(&state.progress.skill_tools);
    let request = InputRequest {
        model: &parts.chosen_model,
        info: parts.model.info(),
        too_long: state.progress.too_long,
        tools: &tools,
        settings: ReplySettings {
            max_output: None,
            effort: parts.chosen_model.effort,
            format: state.pass.answer.clone(),
        },
    };
    let built = match parts.context.next_input(request, scope).await {
        Ok(built) => built,
        Err(ContextError::Store(error)) => return Err(error.into()),
        Err(ContextError::Cancelled) => return Ok(Next::Finish(RunOutcome::Cancelled)),
        Err(error @ (ContextError::DoesNotFit | ContextError::BadPart(_))) => {
            return Ok(Next::Finish(RunOutcome::Failed(Reason::new(
                error.to_string(),
            ))));
        }
    };
    if let Some(report) = built.compaction {
        state.used.models.add(&report.usage);
        parts.save(RunEvent::Compacted(report), scope).await?;
    }
    parts
        .save(RunEvent::InputBuilt(built.report), scope)
        .await?;
    Ok(Next::AskModel(Box::new(built.input)))
}

const LAST_TURN: &str =
    "This is your last turn. Call no tool, and write your answer: what you found, and what is left.";

/// So that a run ends with an answer and not in the middle of its work.
async fn announce_last_turn(state: &RunState, parts: &mut Parts) -> Result<(), NotSaved> {
    if is_last_turn(&state.pass.limits, &state.used) {
        let why = "the limit of turns is almost reached";
        parts.advise("last_turn", LAST_TURN.into(), why).await?;
    }
    Ok(())
}

/// Adds what arrived since the last turn to the conversation, and whether this is the last one.
async fn add_messages(
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<(), NotSaved> {
    for result in state.inbox.take_results() {
        add_result(result, state, parts, scope).await?;
    }
    for (id, message) in state.inbox.take_messages() {
        parts.context.record(Entry::User(message.clone())).await?;
        parts.save(RunEvent::MessageRead(id), scope).await?;
        state.progress.hear(message);
    }
    announce_last_turn(state, parts).await
}

/// Adds the result of a background job to the conversation.
pub(super) async fn add_result(
    result: JobResult,
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<(), NotSaved> {
    state.progress.add_facts(&result.outcome);
    parts
        .context
        .record(Entry::JobFinished(result.clone()))
        .await?;
    parts.save(RunEvent::JobFinished(result), scope).await
}
