//! What the model reads about a workflow.

use std::collections::BTreeMap;

use super::release;
use crate::{
    protocol::{DoneStep, OpenWorkflow, StepEnd, WorkflowName},
    workflows::{current_step, whole_workflow},
};

fn ended(end: StepEnd, values: &[(&str, &str)]) -> DoneStep {
    let values = values.iter();
    let values: BTreeMap<_, _> = values
        .map(|(name, value)| ((*name).into(), (*value).into()))
        .collect();
    DoneStep::new(end, values)
}

#[test]
fn it_begins_with_the_first_step_and_only_names_the_others() {
    let told = whole_workflow(&OpenWorkflow::new(release()));
    for part in [
        "Raise the version by one patch",
        "1. Check (now)\n2. Tag\n3. Publish",
        "Step 1 of 3: Check\n\nBuild and test everything.",
        "- `cargo test` in .",
        "still needed: repo, version.",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    assert!(!told.contains("Push") && !told.contains("agree"), "{told}");
}

#[test]
fn the_next_step_comes_with_the_values_that_are_known() {
    let mut open = OpenWorkflow::new(release());
    open.done.push(ended(StepEnd::Proven, &[]));
    let told = current_step(&open);
    assert!(told.starts_with("Step 2 of 3: Tag"), "{told}");
    assert!(told.contains("Then the user has to agree"), "{told}");
    open.done
        .push(ended(StepEnd::Agreed, &[("version", "1.2.4")]));
    let told = current_step(&open);
    assert!(told.contains("Push 1.2.4."), "{told}");
    assert!(
        told.contains("`gh release view v1.2.4 --repo me/{repo}` in rusty-ide"),
        "{told}"
    );
    assert!(told.contains("still needed: repo."), "{told}");
}

#[test]
fn a_step_that_was_left_out_needs_no_values_any_more() {
    let mut workflow = release();
    workflow.steps.swap(1, 2);
    let mut open = OpenWorkflow::new(workflow);
    open.done.push(ended(StepEnd::Proven, &[]));
    open.done.push(ended(StepEnd::Skipped, &[]));
    let told = current_step(&open);
    assert!(told.contains("Step 3 of 3: Tag"), "{told}");
    assert!(!told.contains("still needed"), "{told}");
}

#[test]
fn the_end_says_what_nobody_proved() {
    let mut open = OpenWorkflow::new(release());
    for end in [StepEnd::Proven, StepEnd::NotProven, StepEnd::Skipped] {
        open.done.push(ended(end, &[]));
    }
    assert_eq!(open.current(), None);
    let told = current_step(&open);
    for part in [
        "1. Check (done, and proven)",
        "2. Tag (done, but not proven)",
        "3. Publish (left out)",
        ".rusty/workflows/release.md",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
}

#[test]
fn a_plan_is_built_as_it_is_and_not_kept_for_the_next_time() {
    let mut plan = release();
    plan.name = WorkflowName("plans/release".into());
    let mut open = OpenWorkflow::new(plan);
    let told = whole_workflow(&open);
    assert!(
        told.contains("Its steps are milestones") && !told.contains("workflow"),
        "{told}"
    );
    open.done = vec![ended(StepEnd::Proven, &[]); 3];
    let told = current_step(&open);
    assert!(told.ends_with("or was left out."), "{told}");
}
