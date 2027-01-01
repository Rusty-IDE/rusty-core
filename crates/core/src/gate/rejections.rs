//! Why a request cannot run.

use super::{tool_rules::is_allowed, Available, AvailableModel};
use crate::{
    protocol::{
        AutoChoice, GoalChoice, Mode, ModelChoice, Reason, ReplyFormat, Ruling, ToolName, ToolRule,
        WorkflowChoice, START_AGENT, WORKFLOW_STEP,
    },
    recipe::{Recipe, WantedTools},
};

/// Every reason. Empty means the request can run.
pub(super) fn reasons_to_reject(
    recipe: &Recipe,
    available: &Available,
    tools: &[ToolRule],
) -> Vec<Reason> {
    let mut reasons = Vec::new();
    reasons.extend(parent_is_unknown(recipe, available));
    reasons.extend(available.skills.as_ref().err().map(|why| why.0.clone()));
    reasons.extend(available.workflow.as_ref().err().map(|why| why.0.clone()));
    reasons.extend(workflow_cannot_start(recipe, available, tools));
    reasons.extend(goal_cannot_be_set(recipe, tools));
    reasons.extend(goal_and_workflow(available));
    reasons.extend(auto_is_not_set_up(recipe, available));
    reasons.extend(unusable_models(recipe, available));
    reasons.extend(unusable_tools(recipe, available, tools));
    reasons.extend(unknown_finish_checks(recipe, available));
    reasons.into_iter().map(Reason).collect()
}

/// Without this a sub-agent would get everything a normal run gets.
fn parent_is_unknown(recipe: &Recipe, available: &Available) -> Option<String> {
    let known = available.parent.as_ref().map(|parent| parent.pass.run);
    (recipe.parent != known).then(|| "The run that asks for this one is not known.".into())
}

/// Such as in plan mode. An open workflow only rests there, but one the user starts now would do nothing.
fn workflow_cannot_start(
    recipe: &Recipe,
    available: &Available,
    tools: &[ToolRule],
) -> Option<String> {
    let starts = matches!(
        recipe.workflow,
        Some(WorkflowChoice::Start(_) | WorkflowChoice::StartText { .. })
    );
    let can_end_steps = is_allowed(&ToolName(WORKFLOW_STEP.into()), tools);
    (starts && available.workflow.is_ok() && !can_end_steps)
        .then(|| "A workflow can only be started in execute mode, with all tools.".into())
}

/// The reviewer is a sub-agent, and in plan mode there would be nothing to review.
pub(super) fn goal_can_be_reviewed(recipe: &Recipe, tools: &[ToolRule]) -> bool {
    recipe.mode != Mode::Plan && is_allowed(&ToolName(START_AGENT.into()), tools)
}

fn goal_cannot_be_set(recipe: &Recipe, tools: &[ToolRule]) -> Option<String> {
    let sets = recipe.goal == Some(GoalChoice::Set);
    (sets && !goal_can_be_reviewed(recipe, tools))
        .then(|| "A goal needs execute or virtual mode, with all tools.".into())
}

/// Each of them would say something else about what to do next.
fn goal_and_workflow(available: &Available) -> Option<String> {
    let has_workflow = matches!(available.workflow, Ok(Some(_)));
    (has_workflow && available.goal.is_some()).then(|| {
        "A chat works on a goal or on a workflow, and not on both. Give up the open one first."
            .into()
    })
}

fn auto_is_not_set_up(recipe: &Recipe, available: &Available) -> Option<String> {
    let wants_auto = matches!(recipe.models, ModelChoice::Auto(_));
    (wants_auto && available.auto == AutoChoice::NotSetUp)
        .then(|| "Automatic model selection is not set up. Pick a model.".into())
}

fn unusable_models(recipe: &Recipe, available: &Available) -> Vec<String> {
    let problems_of = |model| match available.model(model) {
        Some(known) => model_problems(known, recipe),
        None => vec![format!("The model \"{}\" is not known.", model.model.0)],
    };
    recipe
        .models
        .all()
        .into_iter()
        .flat_map(problems_of)
        .collect()
}

fn model_problems(known: &AvailableModel, recipe: &Recipe) -> Vec<String> {
    let info = known.found.info();
    let name = &info.label;
    let wants_tools = recipe.tools != WantedTools::None;
    let wants_json = matches!(recipe.answer, ReplyFormat::Json { .. });
    let problems = [
        (!known.signed_in, format!("Sign in to use {name}.")),
        (
            info.can.run_own_tools,
            format!("{name} runs tools of its own that cannot be controlled."),
        ),
        (
            wants_tools && !info.can.use_tools,
            format!("{name} cannot use tools."),
        ),
        (
            wants_json && !info.can.answer_in_json,
            format!("{name} cannot answer in the wanted form."),
        ),
    ];
    problems
        .into_iter()
        .filter_map(|(is_problem, text)| is_problem.then_some(text))
        .collect()
}

/// A tool asked for by name that does not exist or is refused. Going on without it would surprise the user.
fn unusable_tools(recipe: &Recipe, available: &Available, rules: &[ToolRule]) -> Vec<String> {
    let WantedTools::Only(names) = &recipe.tools else {
        return Vec::new();
    };
    let problem_of = |name| {
        let found = available
            .tools
            .iter()
            .zip(rules)
            .find(|(tool, _)| tool.is_called(name));
        match found.map(|(_, rule)| &rule.ruling) {
            None => Some(format!("There is no tool \"{}\".", name.0)),
            Some(Ruling::Refused(why)) => Some(format!(
                "The tool \"{}\" cannot be used: {}.",
                name.0, why.0
            )),
            Some(Ruling::Allowed { .. }) => None,
        }
    };
    names.iter().filter_map(problem_of).collect()
}

/// Leaving out a check in silence would make unfinished work look finished.
fn unknown_finish_checks(recipe: &Recipe, available: &Available) -> Vec<String> {
    let unknown = recipe
        .finish_checks
        .iter()
        .filter(|check| !available.finish_checks.contains(check));
    unknown
        .map(|check| format!("There is no finish check \"{}\".", check.0))
        .collect()
}
