//! Step 3: run the tools the model asked for.

use futures::future::join_all;

use super::ask_model::not_run;
use crate::{
    protocol::{
        CallDecision, CallOrder, Clock, Entry, Fact, LiveEvent, Reason, RunEvent, RunOutcome,
        RunScope, ToolCallRequest, ToolOutcome, ToolProblem, ToolRunner, WorkTime,
    },
    run::{
        next::{Next, NotSaved},
        progress::RunState,
        watcher::Circling,
        Parts,
    },
};

type Decided = (ToolCallRequest, CallDecision);

/// Decides about every call, runs what is allowed, and saves every result, refusals included.
///
/// Calls run in the order the model asked for them. Neighbours that only read files or start sub-agents run together;
/// anything else runs alone. Results are saved in the order asked, also when a later one is ready first. Commands are asked about when a
/// tool starts them, not here.
///
/// Next: prepare another turn, or finish when the agent goes in circles and advice did not help.
pub(in crate::run) async fn run_tools(
    requests: Vec<ToolCallRequest>,
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    let mut decided = Vec::new();
    for request in requests {
        let decision = parts.tools.decide(&request, &state.progress.skill_tools);
        let event = RunEvent::ToolDecided {
            call: request.call.clone(),
            decision: decision.clone(),
        };
        parts.save(event, scope).await?;
        decided.push((request, decision));
    }
    let tools = parts.tools.clone();
    for group in decided.chunk_by(|one, next| together(one, next, tools.as_ref())) {
        if scope.cancel.is_cancelled() {
            for (request, _) in group {
                let entry = not_run(
                    request.call.clone(),
                    "Not started, because the user stopped the run.",
                );
                parts.context.record(entry).await?;
            }
            continue;
        }
        let outcomes = join_all(
            group
                .iter()
                .map(|call| timed(call, tools.as_ref(), parts.clock.as_ref(), scope)),
        );
        for ((request, _), result) in group.iter().zip(outcomes.await) {
            save_result(request, result, state, parts, scope).await?;
        }
        save_side_work(state, parts, scope).await?;
    }
    after_watching(state, parts, scope).await
}

/// Tells an agent that goes in circles, and stops it when that did not help. A message that waits is read first, because
/// it may change what the agent does.
async fn after_watching(
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<Next, NotSaved> {
    state.inbox.look();
    match state.watcher.circling() {
        Some(Circling::Stop(why)) if state.inbox.is_empty() => {
            return Ok(Next::Finish(RunOutcome::Stopped(Reason(why))));
        }
        Some(Circling::Advise { advice, why }) => {
            parts.advise("in_circles", advice.into(), &why).await?;
            scope.live.send(LiveEvent::Warning(Reason(why)));
        }
        Some(Circling::Stop(_)) | None => {}
    }
    Ok(Next::PrepareTurn)
}

fn together((_, one): &Decided, (_, next): &Decided, tools: &dyn ToolRunner) -> bool {
    let may = |decision: &CallDecision| match decision {
        CallDecision::Run(call) => tools.order(call) == CallOrder::Together,
        CallDecision::Refuse(_) => true,
    };
    may(one) && may(next)
}

/// The outcome of a call, and when it worked.
async fn timed(
    call: &Decided,
    tools: &dyn ToolRunner,
    clock: &dyn Clock,
    scope: &RunScope,
) -> (ToolOutcome, WorkTime) {
    let from = clock.now();
    let outcome = outcome_of(call, tools, scope).await;
    let to = clock.now();
    (outcome, WorkTime { from, to })
}

async fn outcome_of(
    (_, decision): &Decided,
    tools: &dyn ToolRunner,
    scope: &RunScope,
) -> ToolOutcome {
    match decision {
        CallDecision::Run(call) => tools.run(call.clone(), scope).await,
        CallDecision::Refuse(refusal) => ToolOutcome::Failed {
            problem: ToolProblem::Refused,
            text: refusal.text.clone(),
            facts: Vec::new(),
        },
    }
}

/// What tools did besides their results: ask the small model, start sub-agents, and start jobs.
async fn save_side_work(
    state: &mut RunState,
    parts: &Parts,
    scope: &RunScope,
) -> Result<(), NotSaved> {
    if let Some(usage) = parts.used_by_tools.take() {
        state.used.models.add(&usage);
        let asked = RunEvent::ToolsAskedModel { usage };
        parts.save(asked, scope).await?;
    }
    if let Some(usage) = parts.used_by_agents.take() {
        state.used.models.add(&usage);
    }
    for job in state.progress.new_jobs(parts.jobs.running()) {
        parts.save(RunEvent::JobStarted(job), scope).await?;
    }
    Ok(())
}

async fn save_result(
    request: &ToolCallRequest,
    (outcome, worked): (ToolOutcome, WorkTime),
    state: &mut RunState,
    parts: &mut Parts,
    scope: &RunScope,
) -> Result<(), NotSaved> {
    state.used.tool_calls += 1;
    state.progress.add_facts(&outcome);
    state.watcher.saw(request, &outcome);
    // A picture is large, and the entry has it.
    let facts = outcome.facts().iter();
    let facts = facts.filter(|fact| !matches!(fact, Fact::PictureTaken(_)));
    let finished = RunEvent::ToolFinished {
        call: request.call.clone(),
        facts: facts.cloned().collect(),
        worked: Some(worked),
    };
    let entry = Entry::ToolResult {
        call: request.call.clone(),
        outcome,
    };
    parts.context.record(entry).await?;
    parts.save(finished, scope).await
}
