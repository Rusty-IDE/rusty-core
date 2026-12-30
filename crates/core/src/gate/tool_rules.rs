//! Which tools a run may use, and why not the others.

use super::{
    access::{access_in, READING},
    Available, ParentRun,
};
use crate::{
    protocol::{Access, Mode, Reason, Ruling, ToolName, ToolRule, ToolSpec},
    recipe::{Recipe, WantedTools},
};

/// One rule for every tool that exists, in the same order.
pub(super) fn tool_rules(recipe: &Recipe, available: &Available) -> Vec<ToolRule> {
    let rule = |tool: &ToolSpec| ToolRule {
        tool: tool.name.clone(),
        ruling: match why_refused(tool, recipe, available) {
            Some(reason) => Ruling::Refused(reason),
            None => Ruling::Allowed {
                without: left_out(tool, recipe, available.parent.as_ref()),
            },
        },
    };
    available.tools.iter().map(rule).collect()
}

/// The first reason why the run may not use a tool. `None` means it may.
fn why_refused(tool: &ToolSpec, recipe: &Recipe, available: &Available) -> Option<Reason> {
    names_no_access(tool)
        .or_else(|| not_wanted(tool, recipe))
        .or_else(|| mode_forbids(tool, recipe.mode))
        .or_else(|| parent_forbids(tool, recipe, available))
}

/// A tool that does not say what it touches could touch anything.
fn names_no_access(tool: &ToolSpec) -> Option<Reason> {
    tool.access
        .is_empty()
        .then(|| Reason::new("it does not say what access it needs"))
}

fn not_wanted(tool: &ToolSpec, recipe: &Recipe) -> Option<Reason> {
    let wanted = match &recipe.tools {
        WantedTools::Usual => true,
        WantedTools::AllBut(names) => !names.iter().any(|name| tool.is_called(name)),
        WantedTools::Only(names) => names.iter().any(|name| tool.is_called(name)),
        WantedTools::None => false,
    };
    (!wanted).then(|| Reason::new("the request does not ask for it"))
}

fn mode_forbids(tool: &ToolSpec, mode: Mode) -> Option<Reason> {
    let allowed = covers(access_in(mode), &tool.access);
    (!allowed).then(|| Reason(format!("{mode:?} mode does not allow it")))
}

/// A sub-agent never gets more than its parent, starts no agents, and only reads unless it asks for certain tools.
fn parent_forbids(tool: &ToolSpec, recipe: &Recipe, available: &Available) -> Option<Reason> {
    let parent = available.parent.as_ref()?;
    let only_reads = covers(READING, &tool.access);
    if tool.access.contains(&Access::StartAgents) {
        Some(Reason::new("a sub-agent cannot start agents"))
    } else if !is_allowed(&tool.name, &parent.pass.tools) {
        Some(Reason::new("the run that started this one may not use it"))
    } else if recipe.tools == WantedTools::Usual && !only_reads {
        Some(Reason::new(
            "a sub-agent only reads unless it asks for this tool",
        ))
    } else {
        None
    }
}

/// The extra access a tool does not get.
fn left_out(tool: &ToolSpec, recipe: &Recipe, parent: Option<&ParentRun>) -> Vec<Access> {
    let allowed = |access: &Access| {
        access_in(recipe.mode).contains(access)
            && parent.is_none_or(|parent| parent_shares(*access, tool, recipe, parent))
    };
    tool.extra_access
        .iter()
        .filter(|access| !allowed(access))
        .copied()
        .collect()
}

/// Whether a sub-agent's tool gets this extra access, which its parent must have for the same tool.
fn parent_shares(access: Access, tool: &ToolSpec, recipe: &Recipe, parent: &ParentRun) -> bool {
    let parent_has_it = parent.pass.tools.iter().any(|rule| {
        rule.tool == tool.name
            && matches!(&rule.ruling, Ruling::Allowed { without } if !without.contains(&access))
    });
    let asked_for = recipe.tools != WantedTools::Usual || READING.contains(&access);
    parent_has_it && asked_for && access != Access::StartAgents
}

/// Whether the rules allow the tool with this name. One without a rule is not allowed.
pub(super) fn is_allowed(tool: &ToolName, rules: &[ToolRule]) -> bool {
    rules
        .iter()
        .any(|rule| rule.tool == *tool && matches!(rule.ruling, Ruling::Allowed { .. }))
}

fn covers(allowed: &[Access], needed: &[Access]) -> bool {
    needed.iter().all(|access| allowed.contains(access))
}
