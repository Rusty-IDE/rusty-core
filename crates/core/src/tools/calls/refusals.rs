//! What the model is told when a call is refused: what was wrong and how to do it right.

use serde_json::Value;

use crate::protocol::{Reason, Refusal, SkillName, ToolArguments, ToolName, ToolSpec};

/// There is no such tool.
pub(super) fn unknown_tool(name: &str, offered: &[ToolSpec]) -> Refusal {
    let names: Vec<_> = offered.iter().map(|spec| spec.name.0.as_str()).collect();
    Refusal {
        reason: Reason(format!("There is no tool \"{name}\".")),
        text: format!(
            "There is no tool \"{name}\". You can use: {}.",
            names.join(", ")
        ),
    }
}

/// The pass does not allow the tool.
pub(super) fn not_allowed(tool: &ToolName, why: &Reason) -> Refusal {
    let reason = format!("The tool \"{}\" cannot be used: {}.", tool.0, why.0);
    Refusal {
        text: format!("{reason} Do not call it again in this run."),
        reason: Reason(reason),
    }
}

/// The tool belongs to a skill that is not open.
pub(super) fn skill_not_open(tool: &ToolName, skills: &[&SkillName]) -> Refusal {
    let skills: Vec<_> = skills
        .iter()
        .map(|skill| format!("\"{}\"", skill.0))
        .collect();
    let reason = format!(
        "The tool \"{}\" belongs to the skill {}, which is not open.",
        tool.0,
        skills.join(" or ")
    );
    Refusal {
        text: format!("{reason} Open it with switch_skill first, and then call the tool."),
        reason: Reason(reason),
    }
}

/// The arguments as JSON, or a refusal when they are not. They are never repaired.
pub(super) fn readable<'a>(
    spec: &ToolSpec,
    arguments: &'a ToolArguments,
) -> Result<&'a Value, Refusal> {
    match arguments {
        ToolArguments::Json(value) => Ok(value),
        ToolArguments::Broken { problem, .. } => {
            let problem = format!("they are not valid JSON ({problem})");
            Err(bad_arguments(spec, &problem))
        }
    }
}

/// The arguments do not fit the tool.
pub(super) fn bad_arguments(spec: &ToolSpec, problem: &str) -> Refusal {
    let name = &spec.name.0;
    let reason = format!("The arguments of \"{name}\" are wrong: {problem}.");
    Refusal {
        text: format!(
            "{reason} Nothing was done. Call it again with arguments that fit this schema:\n{}",
            spec.arguments
        ),
        reason: Reason(reason),
    }
}
