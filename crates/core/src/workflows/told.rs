//! What the model reads about a workflow.

use std::collections::{BTreeMap, BTreeSet};

use super::values::{filled, missing_in};
use crate::protocol::{Command, OpenWorkflow, Proof, StepEnd, WorkflowStep};

/// Everything about it: what counts for all steps, how far it is, and the current step. The model reads it when a workflow
/// begins, and again with a summary.
pub(crate) fn whole_workflow(open: &OpenWorkflow) -> String {
    let workflow = &open.workflow;
    let parts = [
        format!(
            "The workflow \"{}\" is open. The user wrote it, and it says what has to be done now.",
            workflow.title
        ),
        workflow.about.clone(),
        format!("Its steps:\n{}", steps(open)),
        current_step(open),
    ];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join("\n\n")
}

/// The step to work on, or how to end when there is none left.
pub(crate) fn current_step(open: &OpenWorkflow) -> String {
    let Some(step) = open.current() else {
        return ending(open);
    };
    let heading = format!(
        "Step {} of {}: {}",
        open.done.len() + 1,
        open.workflow.steps.len(),
        step.title
    );
    let parts = [
        heading,
        filled(&step.text, &open.values()),
        proofs(step, open),
        needed_values(open),
    ];
    let mut parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    if step.asks_user {
        parts.push("Then the user has to agree. The core asks them.".into());
    }
    parts.join("\n\n")
}

fn steps(open: &OpenWorkflow) -> String {
    let lines = open.workflow.steps.iter().enumerate().map(|(place, step)| {
        let state = match open.done.get(place) {
            Some(done) => format!(" ({})", in_words(done.end)),
            None if place == open.done.len() => " (now)".into(),
            None => String::new(),
        };
        format!("{}. {}{state}", place + 1, step.title)
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn in_words(end: StepEnd) -> &'static str {
    match end {
        StepEnd::Proven => "done, and proven",
        StepEnd::Agreed => "done, and the user agreed",
        StepEnd::NotProven => "done, but not proven",
        StepEnd::Skipped => "left out",
    }
}

fn proofs(step: &WorkflowStep, open: &OpenWorkflow) -> String {
    if step.proofs.is_empty() {
        return String::new();
    }
    let values = open.values();
    let proofs = step.proofs.iter();
    let lines = proofs.map(|proof| format!("- {}", proof_line(proof, &values)));
    let lines: Vec<_> = lines.collect();
    format!(
        "It is done when these commands end with exit code 0. The core runs them when you report the step:\n{}",
        lines.join("\n")
    )
}

/// The command of a proof and its folder. A value that is not known stays as `{name}`.
pub(super) fn proof_line(proof: &Proof, values: &BTreeMap<String, String>) -> String {
    let command = Command {
        program: proof.program.clone(),
        arguments: proof.arguments.clone(),
        folder: proof.folder.clone(),
        limits: None,
    };
    let command = filled(&command.in_one_line(), values);
    format!("`{command}` in {}", proof.folder.as_str())
}

/// The values that proofs from here on need. The model hears of them early, because it may know one only now.
fn needed_values(open: &OpenWorkflow) -> String {
    let values = open.values();
    let to_come = open.workflow.steps.iter().skip(open.done.len());
    let proofs = to_come.flat_map(|step| &step.proofs);
    let missing: BTreeSet<_> = proofs
        .flat_map(|proof| missing_in(proof, &values))
        .collect();
    if missing.is_empty() {
        return String::new();
    }
    let missing: Vec<_> = missing.into_iter().collect();
    format!(
        "These values are still needed: {}. Give each one with the step in which it becomes known.",
        missing.join(", ")
    )
}

fn ending(open: &OpenWorkflow) -> String {
    format!(
        "Every step is behind you:\n{}\n\nTell the user the result, and name every step that is not proven or was left out. \
         If the text of the workflow was wrong or something was missing in it, suggest one change to \
         .rusty/workflows/{}.md. Make it only when the user agrees.",
        steps(open),
        open.workflow.name.0
    )
}
