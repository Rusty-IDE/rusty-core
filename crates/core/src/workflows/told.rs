//! What the model reads about a workflow.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    file_of,
    values::{filled, missing_in},
};
use crate::protocol::{Command, OpenWorkflow, Proof, StepEnd, Workflow, WorkflowStep};

/// Everything about it: what counts for all steps, how far it is, and the current step. The model reads it when a workflow
/// begins, and again with a summary.
pub(crate) fn whole_workflow(open: &OpenWorkflow) -> String {
    let workflow = &open.workflow;
    let parts = [
        opening(workflow),
        workflow.about.clone(),
        format!("Its steps:\n{}", steps(open)),
        reports(open),
        current_step(open),
    ];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join("\n\n")
}

fn opening(workflow: &Workflow) -> String {
    let title = &workflow.title;
    if workflow.name.is_plan() {
        return format!(
            "The plan \"{title}\" is open. The user has read it and wants it built now. Its steps are milestones. Work on one at a \
             time, and before each one put its own tasks on the task list. The decisions in the plan are made. When one turns out \
             wrong, or a milestone cannot be reached as it is written, do not work around it: say why, and ask the user.\n\n\
             When you report a milestone, another agent looks at it. After that you begin the next one afresh: you still have this \
             plan, your reports and the names of files, and nothing else of the conversation. So write into each report what the \
             later ones need: what is where, what you decided, and what is weak."
        );
    }
    format!(
        "The workflow \"{title}\" is open. The user wrote it, and it says what has to be done now."
    )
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

/// What was said about the milestones of a plan. In a workflow the conversation still has it.
fn reports(open: &OpenWorkflow) -> String {
    if !open.workflow.name.is_plan() {
        return String::new();
    }
    let ended = open.workflow.steps.iter().zip(&open.done).zip(1..);
    let reports = ended.filter(|((_, done), _)| !done.report.is_empty());
    let mut lines = reports.map(|((step, done), number)| {
        let review = done.review.iter();
        let review = review.map(|review| format!("\nThe review of it: {review}"));
        let review: String = review.collect();
        format!(
            "Your report about {number}, \"{}\":\n{}{review}",
            step.title, done.report
        )
    });
    let first = lines.next().unwrap_or_default();
    lines.fold(first, |all, line| all + "\n\n" + &line)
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
    let mut text = format!(
        "Every step is behind you:\n{}\n\nTell the user the result, and name every step that is not proven or was left out.",
        steps(open)
    );
    // Nobody goes through a plan again.
    if !open.workflow.name.is_plan() {
        text.push_str(&format!(
            " If the text of the workflow was wrong or something was missing in it, suggest one change to {}. Make it only when \
             the user agrees.",
            file_of(&open.workflow.name)
        ));
    }
    text
}
