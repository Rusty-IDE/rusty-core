//! The way of a request through the gate.

use super::{
    mcp_rules::mcp_rules,
    rejections::{goal_can_be_reviewed, reasons_to_reject},
    tool_rules::{is_allowed, tool_rules},
    warnings::{usable_small_model, warnings},
    Available,
};
use crate::{
    protocol::{
        CheckName, ContextDraft, ContextSelection, OpenWorkflow, Rejection, RunId, RunPass,
        RunSkills, ToolName, ToolRule, WORKFLOW_FINISHED, WORKFLOW_STEP,
    },
    recipe::{Recipe, WantedTools},
};

/// Lets a request in with a pass, or refuses it with every reason and not only the first.
///
/// It saves nothing and starts nothing. The front door does that with the result.
pub fn let_in(run: RunId, recipe: Recipe, available: &Available) -> Result<RunPass, Rejection> {
    let recipe = inherit_from_parent(recipe, available);
    let tools = tool_rules(&recipe, available);

    let reasons = reasons_to_reject(&recipe, available, &tools);
    if !reasons.is_empty() {
        return Err(Rejection { reasons });
    }

    let workflow = workflow(available, &tools);
    // It rests in plan mode, like a workflow.
    let goal = available.goal.clone();
    let goal = goal.filter(|_| goal_can_be_reviewed(&recipe, &tools));
    // A sub-agent gets one task, and the skills are about whole requests.
    let needs_skill = recipe.tools != WantedTools::None && recipe.parent.is_none();
    let skills = available.skills.clone().ok().filter(|_| needs_skill);
    Ok(RunPass {
        run,
        warnings: warnings(&recipe, available),
        small_model: usable_small_model(&recipe, available),
        mcp_servers: mcp_rules(&recipe, available),
        context: select_context(recipe.context, skills, &tools),
        tools,
        finish_checks: finish_checks(recipe.finish_checks, workflow.as_ref()),
        workflow,
        goal,
        conversation: recipe.conversation,
        parent: recipe.parent,
        mode: recipe.mode,
        models: recipe.models,
        answer: recipe.answer,
        limits: recipe.limits,
        secrets: recipe.secrets,
    })
}

/// The workflow of the chat. A run that cannot end its steps, such as one in plan mode, leaves it alone.
fn workflow(available: &Available, tools: &[ToolRule]) -> Option<OpenWorkflow> {
    let open = available.workflow.clone().ok()?;
    open.filter(|_| is_allowed(&ToolName(WORKFLOW_STEP.into()), tools))
}

/// Those of the request. The one for a workflow does not depend on what the app asks for.
fn finish_checks(mut checks: Vec<CheckName>, workflow: Option<&OpenWorkflow>) -> Vec<CheckName> {
    let of_workflow = CheckName(WORKFLOW_FINISHED.into());
    if workflow.is_some() && !checks.contains(&of_workflow) {
        checks.push(of_workflow);
    }
    checks
}

/// A sub-agent works in the mode and under the secret policy of its parent, with what is left of its limits. What the
/// request says about them does not count.
fn inherit_from_parent(recipe: Recipe, available: &Available) -> Recipe {
    let Some(parent) = &available.parent else {
        return recipe;
    };
    Recipe {
        mode: parent.pass.mode,
        secrets: parent.pass.secrets,
        limits: parent.left.clone(),
        ..recipe
    }
}

/// Leaves out what is about a tool the run may not use, so the model is not told about it.
fn select_context(
    draft: ContextDraft,
    skills: Option<RunSkills>,
    tools: &[ToolRule],
) -> ContextSelection {
    let kept = draft.parts.into_iter().filter(|part| {
        part.needs
            .as_ref()
            .is_none_or(|tool| is_allowed(tool, tools))
    });
    ContextSelection {
        name: draft.name,
        skills,
        parts: kept.map(|part| part.section).collect(),
    }
}
