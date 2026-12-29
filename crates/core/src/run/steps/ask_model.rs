//! Step 2: ask the model.

use std::time::Duration;

use crate::{
    protocol::{
        CallId, Entry, ModelError, ModelInput, Reason, Reply, RunEvent, RunOutcome, RunScope,
        StopReason, TooLong, ToolCallRequest, ToolOutcome, ToolProblem,
    },
    run::{
        next::{Next, NotSaved},
        progress::RunState,
        Parts,
    },
};

/// What a reply means for the run.
#[derive(Debug, Clone, PartialEq)]
enum Meaning {
    /// Run these tools.
    Calls(Vec<ToolCallRequest>),
    /// The model thinks it is done.
    Answer,
    /// The length limit ended it.
    CutOff,
    /// It holds nothing to work with.
    Empty,
    /// The user stopped it.
    Stopped,
    /// The model or its provider does not go on.
    Refused(Reason),
}

/// Sends the input, waits for the complete reply and saves it. The model shows it while it arrives, and tries again by
/// itself when the connection fails.
///
/// | What comes back | What happens |
/// |---|---|
/// | Tool calls | Run them |
/// | An answer | Check whether the work is finished |
/// | Cut off at the length limit | Keep the part, refuse its tool calls, ask to continue in smaller pieces |
/// | Nothing at all | Ask again |
/// | Refused, or a reason we do not know | The run fails with that reason |
/// | The input was too long | The first step makes a shorter one, at most 3 times in a row |
/// | The user stopped the run | Keep the part that arrived |
/// | Any other error | The run fails |
///
/// After two replies in a row that were cut off or empty the run fails. A good reply starts the count again.
pub(in crate::run) async fn ask_model(
    input: &ModelInput,
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    state.used.turns += 1;
    let reply = match parts.model.reply(input, scope).await {
        Ok(reply) => reply,
        Err(error) => return Ok(after_error(&error, state)),
    };
    state.progress.input_accepted();
    state.used.models.add(&reply.usage);
    let meaning = meaning(&reply);
    // Providers do not accept an empty reply in the history.
    if meaning != Meaning::Empty {
        parts.context.record(Entry::Reply(reply.clone())).await?;
    }
    let replied = RunEvent::ModelReplied {
        usage: reply.usage.clone(),
        stop: reply.stop.clone(),
    };
    parts.save(replied, scope).await?;
    state.progress.said(&reply.text());
    go_on(meaning, &reply, state, parts, scope).await
}

fn meaning(reply: &Reply) -> Meaning {
    let calls = reply.tool_calls();
    let has_text = !reply.text().trim().is_empty();
    match &reply.stop {
        StopReason::Finished | StopReason::ToolCalls if !calls.is_empty() => Meaning::Calls(calls),
        StopReason::Finished | StopReason::ToolCalls if has_text => Meaning::Answer,
        StopReason::Finished | StopReason::ToolCalls => Meaning::Empty,
        StopReason::OutputLimit if calls.is_empty() && !has_text => Meaning::Empty,
        StopReason::OutputLimit => Meaning::CutOff,
        StopReason::Stopped if has_text => Meaning::Stopped,
        StopReason::Stopped => Meaning::Empty,
        StopReason::Refused => Meaning::Refused(Reason::new("the model refused to answer")),
        StopReason::Other(why) => Meaning::Refused(Reason::new(format!(
            "the model stopped for this reason: {why}"
        ))),
    }
}

async fn go_on(
    meaning: Meaning,
    reply: &Reply,
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    let (advice, reason) = match meaning {
        Meaning::Calls(calls) => {
            state.progress.good_reply();
            return Ok(Next::RunTools(calls));
        }
        Meaning::Answer => {
            state.progress.good_reply();
            return Ok(Next::CheckFinish);
        }
        Meaning::Refused(why) => {
            refuse_calls(reply, parts).await?;
            return Ok(Next::Finish(RunOutcome::Failed(why)));
        }
        // The loop sees that the run was stopped.
        Meaning::Stopped => return Ok(Next::PrepareTurn),
        Meaning::Empty if scope.cancel.is_cancelled() => return Ok(Next::PrepareTurn),
        Meaning::CutOff => {
            refuse_calls(reply, parts).await?;
            (
                "Your reply was cut off at the length limit. Go on where it stopped, in smaller pieces. Tool calls in \
                 it were not run.",
                "the reply was cut off",
            )
        }
        Meaning::Empty => (
            "Your reply was empty. Go on with the work, or give your answer.",
            "the reply was empty",
        ),
    };
    if !state.progress.bad_reply() {
        return Ok(Next::Finish(failed(
            "the model gave two unusable replies in a row",
        )));
    }
    parts.advise("reply", advice.into(), reason).await?;
    Ok(Next::PrepareTurn)
}

/// Every call needs a result, or the history is not valid.
async fn refuse_calls(reply: &Reply, parts: &mut Parts) -> Result<(), NotSaved> {
    for request in reply.tool_calls() {
        let text = "Not run, because the reply broke off and the call may be incomplete.";
        let entry = not_run(request.call, text);
        parts.context.record(entry).await?;
    }
    Ok(())
}

/// The result of a call that never started.
pub(super) fn not_run(call: CallId, text: &str) -> Entry {
    let outcome = ToolOutcome::Failed {
        problem: ToolProblem::Refused,
        text: text.into(),
        facts: Vec::new(),
    };
    Entry::ToolResult { call, outcome }
}

fn after_error(error: &ModelError, state: &mut RunState) -> Next {
    if let ModelError::WindowFull { limit } = error {
        if state.progress.input_refused(TooLong { limit: *limit }) {
            return Next::PrepareTurn;
        }
    }
    let outcome = match error {
        ModelError::Cancelled => RunOutcome::Cancelled,
        ModelError::RateLimited {
            retry_after: Some(wait),
        } => failed(&format!("{error}; try again in {}", in_words(*wait))),
        ModelError::SignInNeeded
        | ModelError::RateLimited { retry_after: None }
        | ModelError::WindowFull { .. }
        | ModelError::Temporary(_)
        | ModelError::ModelNotAvailable(_)
        | ModelError::BadRequest(_)
        | ModelError::BadReply(_)
        | ModelError::Blocked(_) => failed(&error.to_string()),
    };
    Next::Finish(outcome)
}

fn in_words(wait: Duration) -> String {
    let minutes = wait.as_secs().div_ceil(60);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

fn failed(why: &str) -> RunOutcome {
    RunOutcome::Failed(Reason::new(why))
}
