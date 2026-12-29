//! Puts together what the loop works with.

use std::sync::Arc;

use super::{
    available::Gathered, connections::Connections, mcp_servers::offered_by_servers,
    parts::CoreParts, pick_model::pick_model, StartError,
};
use crate::{
    context::{conversation::ChatKind, Chat, OpenChat},
    gate::Available,
    mcp::Offered,
    models::{Retrying, Shielded},
    protocol::{
        ConversationContext, Entry, Model, ModelRef, RunPass, SecretPolicy, Skill, Tool,
        UserMessage,
    },
    run::Parts,
    tools::Toolbox,
};

/// Picks the model, connects to the MCP servers, puts the pass around the tools, and opens the conversation. The user's message is recorded last, because
/// after it nothing may go wrong any more.
pub(super) async fn open_run(
    pass: &RunPass,
    request: UserMessage,
    Gathered {
        chat,
        available,
        tools,
        finish_checks,
        skills,
        chosen,
        sub_agents,
    }: Gathered,
    connections: &Connections,
    core: &CoreParts,
) -> Result<Parts, StartError> {
    let chosen_model = pick_model(pass, &request, &chat, core).await?;
    let servers = offered_by_servers(pass, core).await?;
    let tools = toolbox(pass, tools, &skills, servers.offered)?;
    let create = |model: &ModelRef| create_model(model, &available, pass.secrets, core);
    let model = create(&chosen_model)?;
    let summariser = match &pass.small_model {
        Some(small) => create(small)?,
        None => model.clone(),
    };
    let chat = OpenChat {
        conversation: pass.conversation,
        kind: kind_of_chat(&available),
        run: pass.run,
        selection: servers.selection,
        mode: pass.mode,
        summariser,
    };
    let context = core.contexts.open(chat).await;
    let mut context = context.map_err(StartError::because)?;
    begin(&mut context, chosen, request).await?;
    let checks = finish_checks.into_iter();
    Ok(Parts {
        context: Box::new(context),
        chosen_model,
        model,
        tools: Arc::new(tools),
        sub_agents,
        used_by_tools: connections.used_by_tools.clone(),
        used_by_agents: connections.used_by_agents.clone(),
        jobs: connections.jobs.clone(),
        events: core.events.clone(),
        finish_checks: checks
            .filter(|check| pass.finish_checks.contains(check.name()))
            .collect(),
        clock: connections.clock.clone(),
    })
}

fn kind_of_chat(available: &Available) -> ChatKind {
    match &available.parent {
        Some(parent) => ChatKind::SubAgentOf(parent.pass.conversation),
        None => ChatKind::User,
    }
}

async fn begin(
    context: &mut Chat,
    chosen: Vec<Entry>,
    request: UserMessage,
) -> Result<(), StartError> {
    for about in chosen {
        let recorded = context.record(about).await;
        recorded.map_err(StartError::because)?;
    }
    let begun = context.begin(request).await;
    begun.map_err(StartError::because)
}

/// The tools of the run and of the servers. Those of a skill are kept back until it opens.
fn toolbox(
    pass: &RunPass,
    tools: Vec<Arc<dyn Tool>>,
    skills: &[Skill],
    servers: Offered,
) -> Result<Toolbox, StartError> {
    let tools = [tools, servers.tools].concat();
    let rules = [&pass.tools[..], &servers.rules].concat();
    let tools = Toolbox::new(tools, &rules).map_err(StartError::because)?;
    Ok(tools.with_skills(skills))
}

/// A model with everything around it: secrets are looked for first, then a call that fails is repeated.
pub(super) fn create_model(
    wanted: &ModelRef,
    available: &Available,
    secrets: SecretPolicy,
    core: &CoreParts,
) -> Result<Arc<dyn Model>, StartError> {
    let known = available.model(wanted);
    let known = known.ok_or_else(|| StartError::because("the model is not known"))?;
    let integration = core.integration(&wanted.integration);
    let integration = integration.map_err(StartError::because)?;
    let model = integration.model(known.found.info().clone(), wanted.credential.clone());
    let model = model.map_err(StartError::because)?;
    let retrying = Retrying::new(model, core.clock.clone());
    Ok(Arc::new(Shielded::new(Arc::new(retrying), secrets)))
}
