//! The way from a request to a working run.

use std::sync::Arc;

use super::{
    available::gather,
    connections::Connections,
    open_run::open_run,
    parts::CoreParts,
    sub_agents::TakenOver,
    working_run::{work, ReadyRun},
    RunHandle, StartError,
};
use crate::{
    gate::let_in,
    protocol::{Reason, RunEvent, RunOutcome, Sequence},
    recipe::Recipe,
    session::{close_broken_runs, KeptLease},
};

/// Has a request checked and starts it.
///
/// 1. Close runs that broke off, so an old lease is not in the way.
/// 2. Give the run its id and take the lease of the chat. If another run has it, stop here.
/// 3. Load the chat, and gather what exists: models, workspace, skills, tools and finish checks.
/// 4. Ask the gatekeeper, and save the pass or the rejection as the first event.
/// 5. Pick the model, connect to the MCP servers of the pass, put the pass around the tools, and open the conversation.
/// 6. Record the user's message.
/// 7. Start the loop, in a task of its own.
///
/// A failure after step 2 gives the lease back. One after step 4 also saves `Failed` as the last event, so every
/// run that was let in has an ending. A rejected or failed message is not in the conversation; the app gives it back.
///
/// A tool source that cannot be reached does not stop the run. The pass has a warning then, or for an MCP server the event
/// `ServerMissing`.
pub(super) async fn start_run(
    recipe: Recipe,
    core: &Arc<CoreParts>,
) -> Result<RunHandle, StartError> {
    close_broken_runs(core.stores.leases.as_ref(), core.events.as_ref()).await?;
    let connections = Connections::new(
        recipe.conversation,
        core.clock.clone(),
        core.lasting_jobs.clone(),
    );
    let (ready, lease, handle) = prepare(recipe, None, connections, core).await?;
    tokio::spawn(work(ready, lease, core.clone()));
    Ok(handle)
}

/// Steps 2 to 6. The run can be followed and stopped then, and only has to begin its work.
///
/// A sub-agent comes in here, with what it takes over from the run that starts it.
pub(super) async fn prepare(
    recipe: Recipe,
    taken_over: Option<TakenOver>,
    connections: Connections,
    core: &Arc<CoreParts>,
) -> Result<(ReadyRun, KeptLease, RunHandle), StartError> {
    let lease = KeptLease::take(core.stores.leases.clone(), &connections.scope).await?;
    match get_ready(recipe, taken_over, connections, core).await {
        Ok((ready, handle)) => {
            core.active.add(ready.connections.controls.clone());
            Ok((ready, lease, handle))
        }
        Err(problem) => {
            lease.release().await;
            Err(problem)
        }
    }
}

/// Steps 3 to 6.
async fn get_ready(
    recipe: Recipe,
    taken_over: Option<TakenOver>,
    connections: Connections,
    core: &Arc<CoreParts>,
) -> Result<(ReadyRun, RunHandle), StartError> {
    let run = connections.scope.run;
    let request = recipe.message.clone();
    // An old chat is converted here.
    let chat = core.chat(recipe.conversation).await?;
    let gathered = gather(&recipe, taken_over, chat, &connections, core).await?;
    let pass = match let_in(run, recipe, &gathered.available) {
        Ok(pass) => pass,
        Err(rejection) => {
            let rejected = RunEvent::Rejected(rejection.clone());
            core.events.append(run, &rejected).await?;
            return Err(StartError::Rejected(rejection));
        }
    };
    let let_in = RunEvent::LetIn(Box::new(pass.clone()));
    core.events.append(run, &let_in).await?;
    let opened = async {
        let events = core.stores.events.clone();
        let handle = RunHandle::follow(connections.controls.clone(), events, Sequence(0)).await?;
        let parts = open_run(&pass, request.clone(), gathered, &connections, core).await?;
        Ok::<_, StartError>((parts, handle))
    };
    match opened.await {
        Ok((parts, handle)) => {
            let ready = ReadyRun {
                pass,
                request,
                parts,
                connections,
            };
            Ok((ready, handle))
        }
        Err(problem) => {
            let failed = RunEvent::Finished(RunOutcome::Failed(Reason::new(problem.to_string())));
            core.events.append(run, &failed).await?;
            Err(problem)
        }
    }
}
