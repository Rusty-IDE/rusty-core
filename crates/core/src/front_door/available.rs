//! What exists for a request, before the gatekeeper decides about it.

use std::sync::Arc;

use super::{
    connections::Connections,
    goals::{about_goal, goal_of},
    open_run::create_model,
    parts::CoreParts,
    run_clock::{UnhurriedApprover, UnhurriedUser},
    skills::skills_of,
    sub_agents::{StartedAgents, TakenOver},
    workflows::{about_workflow, workflow_of},
    StartError,
};
use crate::{
    analysis::CodeNotWorse,
    context::conversation::StoredConversation,
    gate::{usable_small_model, Available, AvailableModel, ParentRun},
    models::{Counted, Patience},
    protocol::{
        Approver, AskUser, AutoChoice, CheckName, CredentialError, Entry, Model, ModelChoice,
        ModelRef, Reason, RunScope, Skill, SkillName, SubAgents, Tool,
    },
    recipe::{Recipe, SmartTools},
    run::{FinishCheck, PagesCanOpen, WorkTested},
    skills::FoundSkills,
    tools::{SmallModel, ToolEnvironment, WorkflowWork, Workspace},
};

/// What was found for a request.
pub(super) struct Gathered {
    /// The chat as it was before the request.
    pub chat: StoredConversation,
    pub available: Available,
    /// The tools themselves, in the order of `available.tools`.
    pub tools: Vec<Arc<dyn Tool>>,
    /// The finish checks themselves, in the order of `available.finish_checks`.
    pub finish_checks: Vec<Arc<dyn FinishCheck>>,
    /// The skills that exist.
    pub skills: Vec<Skill>,
    /// What the chat gets to read when the user started or gave up a workflow or a goal.
    pub chosen: Vec<Entry>,
    /// Starts the reviewer of a goal, and what the tool for it starts.
    pub sub_agents: Arc<dyn SubAgents>,
}

/// Finds the models, tools and finish checks the request can use.
///
/// The tools are created here and not after the gate, because only a tool can say what it is and what access it needs. The
/// pass is put around them afterwards, and until then nothing can call them.
pub(super) async fn gather(
    recipe: &Recipe,
    taken_over: Option<TakenOver>,
    chat: StoredConversation,
    connections: &Connections,
    core: &Arc<CoreParts>,
) -> Result<Gathered, StartError> {
    let FoundSkills { skills, ways, .. } = core.skills().await;
    let approver = approver(connections, core);
    let (parent, workspace) = workspace(recipe, taken_over, &chat, approver.clone(), core)?;
    let finish_checks = finish_checks(&workspace, core);
    let mut available = Available {
        models: models(recipe, core).await,
        auto: auto(recipe, core).await,
        tools: Vec::new(),
        skills: skills_of(recipe, &chat, &skills),
        workflow: workflow_of(recipe, &chat, core).await,
        goal: goal_of(recipe, &chat),
        finish_checks: names(&finish_checks),
        missing: Vec::new(),
        parent,
    };
    let sub_agents = StartedAgents::of_run(recipe, &workspace, connections, core);
    let environment = ToolEnvironment {
        user: user(connections, core),
        sub_agents: sub_agents.clone(),
        workspace,
        outputs: core.outputs.clone(),
        jobs: connections.jobs.clone(),
        small_model: small_model(recipe, &available, connections, core)?,
        used: connections.used_by_tools.clone(),
        chosen_skill: chosen_skill(&available),
        skills: skills.clone(),
        ways,
        workflow: workflow_work(&available, approver),
    };
    Ok(Gathered {
        tools: tools(&environment, &connections.scope, core, &mut available).await,
        chosen: chosen_by_user(recipe, &available),
        chat,
        available,
        finish_checks,
        skills,
        sub_agents,
    })
}

fn workflow_work(available: &Available, approver: Arc<dyn Approver>) -> Option<WorkflowWork> {
    let open = available.workflow.clone().ok().flatten();
    open.map(|open| WorkflowWork { open, approver })
}

/// Told before the user's message. It can be both, such as giving up a workflow to set a goal.
fn chosen_by_user(recipe: &Recipe, available: &Available) -> Vec<Entry> {
    let open = available.workflow.as_ref().ok().and_then(Option::as_ref);
    let workflow = about_workflow(recipe.workflow.as_ref(), open);
    workflow
        .into_iter()
        .chain(about_goal(recipe.goal))
        .collect()
}

/// Those of the core, and the ones that need to know something about this run.
fn finish_checks(workspace: &Workspace, core: &CoreParts) -> Vec<Arc<dyn FinishCheck>> {
    let pages = match workspace.browser {
        Some(_) => PagesCanOpen::Yes,
        None => PagesCanOpen::No,
    };
    let mut checks = core.finish_checks.clone();
    checks.push(Arc::new(WorkTested::new(pages)));
    if let Some(analysis) = &core.analysis {
        let check = CodeNotWorse::new(analysis.clone(), workspace.changes.clone());
        checks.push(Arc::new(check));
    }
    checks
}

fn chosen_skill(available: &Available) -> SkillName {
    let chosen = available.skills.as_ref().map(|skills| &skills.chosen);
    chosen.map_or_else(|_| SkillName::usual(), |skill| skill.name.clone())
}

fn names(checks: &[Arc<dyn FinishCheck>]) -> Vec<CheckName> {
    checks.iter().map(|check| check.name().clone()).collect()
}

/// The tools of every source. Notes in `available` what they are, and why some are missing.
async fn tools(
    environment: &ToolEnvironment,
    scope: &RunScope,
    core: &CoreParts,
    available: &mut Available,
) -> Vec<Arc<dyn Tool>> {
    let mut tools = Vec::new();
    for source in &core.tools {
        match source.tools(environment, scope).await {
            Ok(found) => tools.extend(found),
            Err(problem) => available.missing.push(Reason::new(problem.to_string())),
        }
    }
    available.tools = tools.iter().map(|tool| tool.spec().clone()).collect();
    tools
}

/// Every model the request names. One of an unknown integration is left out, and the gatekeeper then refuses it.
async fn models(recipe: &Recipe, core: &CoreParts) -> Vec<AvailableModel> {
    let mut models = Vec::new();
    for model in recipe.models.all().into_iter().chain(&recipe.small_model) {
        let Ok(integration) = core.integration(&model.integration) else {
            continue;
        };
        let find = core
            .catalog
            .find(integration.as_ref(), &model.credential, &model.model);
        let found = find.await;
        models.push(AvailableModel {
            model: model.clone(),
            found,
            signed_in: !integration.needs_credential() || is_signed_in(model, core).await,
            cost_known: integration.tells_cost(),
        });
    }
    models
}

/// Whether the request may say Auto.
async fn auto(recipe: &Recipe, core: &CoreParts) -> AutoChoice {
    match &recipe.models {
        ModelChoice::Auto(levels)
            if core.rater.is_some() && is_signed_in(&levels.rated_by, core).await =>
        {
            AutoChoice::Possible
        }
        ModelChoice::Auto(_) | ModelChoice::One(_) => AutoChoice::NotSetUp,
    }
}

/// When the place for credentials does not answer, the model call says what is wrong.
async fn is_signed_in(model: &ModelRef, core: &CoreParts) -> bool {
    !matches!(
        core.credentials.get(&model.credential).await,
        Err(CredentialError::Missing(_) | CredentialError::SignInNeeded(_))
    )
}

/// Answers questions while the clock of the run stands still.
fn user(connections: &Connections, core: &CoreParts) -> Arc<dyn AskUser> {
    Arc::new(UnhurriedUser {
        user: core.user.clone(),
        clock: connections.clock.clone(),
    })
}

/// Asks for approval while the clock of the run stands still.
fn approver(connections: &Connections, core: &CoreParts) -> Arc<dyn Approver> {
    Arc::new(UnhurriedApprover {
        approver: core.approver.clone(),
        clock: connections.clock.clone(),
    })
}

/// A sub-agent works in that of its parent.
fn workspace(
    recipe: &Recipe,
    taken_over: Option<TakenOver>,
    chat: &StoredConversation,
    approver: Arc<dyn Approver>,
    core: &CoreParts,
) -> Result<(Option<ParentRun>, Workspace), StartError> {
    if let Some(TakenOver { parent, workspace }) = taken_over {
        return Ok((Some(parent), workspace));
    }
    let workspace = core.workspace.open(
        recipe.conversation,
        chat.next_number(),
        recipe.mode,
        approver,
    );
    Ok((None, workspace.map_err(StartError::because)?))
}

/// The small model for the tools. What it uses is counted. They work without it, too, so nobody waits long for it.
fn small_model(
    recipe: &Recipe,
    available: &Available,
    connections: &Connections,
    core: &CoreParts,
) -> Result<SmallModel, StartError> {
    let Some(model) = usable_small_model(recipe, available) else {
        return Ok(SmallModel::default());
    };
    let name = format!("{}/{}", model.integration.0, model.model.0);
    let model = create_model(&model, available, recipe.secrets, Patience::Short, core)?;
    let meter = connections.used_by_tools.clone();
    let model: Arc<dyn Model> = Arc::new(Counted::new(model, meter, name, core.events.clone()));
    let SmartTools {
        reading,
        searching,
        web,
        outputs,
    } = recipe.smart_tools;
    Ok(SmallModel {
        reading: reading.then(|| model.clone()),
        searching: searching.then(|| model.clone()),
        web: web.then(|| model.clone()),
        outputs: outputs.then_some(model),
    })
}
