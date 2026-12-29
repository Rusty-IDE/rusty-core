//! What the author of a workflow is told about it.

use super::{read, release};
use crate::{
    protocol::WorkflowStep,
    workflows::{not_enforced, understood},
};

#[test]
fn every_rule_is_repeated_as_the_core_understood_it() {
    let expected = "\
The core understood \"Release a new version\" like this:

1. Check
   - proven by `npm test -- --reporter one line` in rusty-ide
   - proven by `cargo test` in .
2. Tag
   - the user has to agree
3. Publish
   - proven by `gh release view v{version} --repo me/{repo}` in rusty-ide

The value {repo} must be known at the end of step 3.

The value {version} must be known at the end of step 3.";
    assert_eq!(understood(&release()), expected);
}

#[test]
fn a_value_is_named_with_the_first_step_that_needs_it() {
    let text = "# A\n## B\nWork.\n## C\n- done when: `x {tag}`\n## D\n- done when: `y {tag}`\n";
    let told = understood(&read(text).expect("it is right"));
    assert!(told.contains("1. B\n   - nothing is enforced\n"), "{told}");
    assert!(
        told.ends_with("{tag} must be known at the end of step 2."),
        "{told}"
    );
}

#[test]
fn lines_that_only_look_like_a_rule_are_found() {
    let text = "# A\nDone when all is well.\n## B\n- Ask me before you push.\nThen ask me.\n  * done when: `x`\n- ask me\n";
    let workflow = read(text).expect("it is right");
    assert_eq!(
        not_enforced(&workflow),
        ["- Ask me before you push.", "Done when all is well."]
    );
    assert_eq!(
        not_enforced(&release()),
        ["- ask me if a file looks unfinished"]
    );
}

/// The skill shows one whole workflow, which the model will copy.
#[test]
fn the_example_of_the_skill_is_right() {
    let skill = include_str!("../../skills/built_in/workflow-author.md");
    let (_, example) = skill.split_once("```markdown\n").expect("it has one");
    let (example, _) = example.split_once("```").expect("it ends");
    let workflow = read(example).expect("it is right");
    assert_eq!(not_enforced(&workflow), [""; 0]);
    let without_rule = |step: &&WorkflowStep| step.proofs.is_empty() && !step.asks_user;
    assert_eq!(workflow.steps.iter().find(without_rule), None);
}
