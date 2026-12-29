//! What the core understood of a workflow file, for the agent that wrote it.

use std::collections::BTreeMap;

use super::told::proof_line;
use super::values::names_in;
use crate::protocol::{Workflow, WorkflowStep};

/// The steps with what the core enforces in each, and the values the agent will have to bring.
pub(crate) fn understood(workflow: &Workflow) -> String {
    let steps = workflow.steps.iter().zip(1..);
    let steps: Vec<_> = steps
        .map(|(step, number)| format!("{number}. {}\n{}", step.title, enforced(step)))
        .collect();
    let mut text = format!(
        "The core understood \"{}\" like this:\n\n{}",
        workflow.title,
        steps.join("\n")
    );
    for (name, step) in first_needed(workflow) {
        text.push_str(&format!(
            "\n\nThe value {{{name}}} must be known at the end of step {step}."
        ));
    }
    text
}

fn enforced(step: &WorkflowStep) -> String {
    let proofs = step.proofs.iter();
    let proofs =
        proofs.map(|proof| format!("   - proven by {}", proof_line(proof, &BTreeMap::new())));
    let mut lines: Vec<_> = proofs.collect();
    if step.asks_user {
        lines.push("   - the user has to agree".into());
    }
    if lines.is_empty() {
        lines.push("   - nothing is enforced".into());
    }
    lines.join("\n")
}

/// Each value with the first step whose proof needs it.
fn first_needed(workflow: &Workflow) -> BTreeMap<&str, usize> {
    let mut needed = BTreeMap::new();
    for (step, number) in workflow.steps.iter().zip(1..) {
        for proof in &step.proofs {
            for name in proof.arguments.iter().flat_map(|word| names_in(word)) {
                needed.entry(name).or_insert(number);
            }
        }
    }
    needed
}

/// Lines that look like a rule and are none, such as "ask me before you push". The author may count on them.
pub(crate) fn not_enforced(workflow: &Workflow) -> Vec<&str> {
    let steps = workflow.steps.iter().map(|step| step.text.as_str());
    let lines = steps.chain([workflow.about.as_str()]).flat_map(str::lines);
    lines.filter(|line| looks_like_a_rule(line)).collect()
}

fn looks_like_a_rule(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '-', '*']).to_lowercase();
    line.starts_with("ask me") || line.starts_with("done when")
}
