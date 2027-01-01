//! Reading workflow files.

use super::{read, release};
use crate::{
    protocol::{Command, CommandLimits, Proof},
    test_support::{path, put},
    workflows::{
        find_workflows,
        values::{command_of, problem_with},
    },
};
use std::{collections::BTreeMap, time::Duration};

fn proof(program: &str, arguments: &[&str], folder: &str) -> Proof {
    Proof {
        program: program.into(),
        arguments: arguments.iter().map(|word| (*word).into()).collect(),
        folder: path(folder),
    }
}

#[test]
fn a_file_is_steps_with_rules_and_free_text() {
    let workflow = release();
    assert_eq!(workflow.title, "Release a new version");
    assert_eq!(
        workflow.about,
        "Raise the version by one patch, unless I say another one."
    );
    let [check, tag, publish] = &workflow.steps[..] else {
        panic!("{workflow:?}");
    };
    // An item of a list that is no rule stays in the text.
    assert_eq!(check.text, "Build and test everything.\n- first the core");
    let tests = ["test", "--", "--reporter", "one line"];
    let proofs = [
        proof("npm", &tests, "rusty-ide"),
        proof("cargo", &["test"], "."),
    ];
    assert_eq!(check.proofs, proofs);
    assert_eq!(
        [check.asks_user, tag.asks_user, publish.asks_user],
        [false, true, false]
    );
    assert_eq!(tag.title, "Tag");
    assert!(publish
        .text
        .ends_with("- ask me if a file looks unfinished"));
    assert_eq!(publish.proofs[0].folder, path("rusty-ide"));
}

#[test]
fn what_stands_in_a_code_block_is_text() {
    let workflow = read("# T\n## One\n```sh\n# a comment\n## b\n- ask me\n```\n- ask me\n");
    let workflow = workflow.expect("it is right");
    assert_eq!(workflow.steps.len(), 1);
    assert_eq!(
        workflow.steps[0].text,
        "```sh\n# a comment\n## b\n- ask me\n```"
    );
    assert!(workflow.steps[0].asks_user);
}

#[test]
fn a_rule_that_is_not_understood_is_never_left_out() {
    for (line, problem) in [
        ("- done when the tests pass", "write it like this"),
        ("- done when: npm test", "write it like this"),
        ("- done when: `npm test` rusty-ide", "write it like this"),
        ("- done when: ``", "the command is empty"),
        (
            "- done when: `echo 'a`",
            "a quote in the command is not closed",
        ),
        ("- done when: `npm ci && npm test`", "\"&&\" does not work"),
        ("- done when: `{tool} test`", "cannot be a value"),
        ("- done when: `npm test` in ../other", "../other"),
        ("# Second", "a second title"),
    ] {
        let problems = read(&format!("# T\n## One\n{line}\n")).expect_err(line);
        assert_eq!(problems.len(), 1, "{line}: {problems:?}");
        let said = &problems[0];
        assert!(
            said.starts_with("line 3: ") && said.contains(problem),
            "{said}"
        );
    }
}

#[test]
fn every_problem_of_a_file_is_told() {
    let problems = read("- ask me\n").expect_err("it is no workflow");
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].contains("before the first step"));
    assert!(problems[1].contains("no title") && problems[2].contains("no steps"));
    let long = format!("# T\n## One\n{}", "a".repeat(40_000));
    let problems = read(&long).expect_err("it is too long");
    assert!(problems[0].contains("longer than"), "{problems:?}");
}

#[test]
fn only_markdown_files_count_and_a_wrong_one_says_where_it_is() {
    let folder = tempfile::tempdir().expect("the system has a folder for this");
    assert_eq!(find_workflows(folder.path()), Default::default());
    for (file, text) in [
        ("b.md", "# B\n## One\n"),
        ("a.md", "# A\n## One\n"),
        ("old.json", "{}"),
        ("wrong.md", "# W\n"),
    ] {
        put(folder.path(), &format!(".rusty/workflows/{file}"), text);
    }
    let found = find_workflows(folder.path());
    let names: Vec<_> = found
        .workflows
        .iter()
        .map(|it| it.name.0.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(found.problems.len(), 1);
    let problem = &found.problems[0].0;
    assert!(
        problem.starts_with(".rusty/workflows/wrong.md: it has no steps"),
        "{problem}"
    );
}

const LIMITS: CommandLimits = CommandLimits {
    total: Duration::from_secs(1),
    quiet: None,
};

#[test]
fn a_value_fills_one_word_and_cannot_add_another() {
    let publish = &release().steps[2].proofs[0];
    let mut values = BTreeMap::from([("version".to_owned(), "1.2 --force".to_owned())]);
    let missing = command_of(publish, &values, LIMITS).expect_err("the repository is missing");
    assert_eq!(missing, ["repo"]);
    values.insert("repo".into(), "ide".into());
    let command = command_of(publish, &values, LIMITS).expect("nothing is missing");
    let arguments = ["release", "view", "v1.2 --force", "--repo", "me/ide"];
    let expected = Command {
        program: "gh".into(),
        arguments: arguments.map(Into::into).to_vec(),
        folder: path("rusty-ide"),
        limits: Some(LIMITS),
    };
    assert_eq!(command, expected);
}

#[test]
fn a_value_that_would_change_the_command_is_refused() {
    for (name, value) in [
        ("tag", "--help"),
        ("tag", " "),
        ("tag", "a\nb"),
        ("tag", "{other}"),
        ("Tag", "1"),
        ("", "1"),
    ] {
        assert!(problem_with(name, value).is_some(), "{name}: {value}");
    }
    assert_eq!(problem_with("tag_2", "v0.1.80"), None);
}

#[test]
fn a_plan_is_never_mixed_up_with_a_workflow_of_the_same_name() {
    let folder = tempfile::tempdir().expect("the system has a folder for this");
    for (file, text) in [
        ("workflows/albums.md", "# Repeated\n## One\n"),
        ("plans/albums.md", "# Built once\n## One\n"),
        ("plans/wrong.md", "# W\n"),
    ] {
        put(folder.path(), &format!(".rusty/{file}"), text);
    }
    let found = find_workflows(folder.path());
    let named = found.workflows.iter().map(|it| {
        let (name, title) = (it.name.0.as_str(), it.title.as_str());
        (name, title, it.name.is_plan())
    });
    let named: Vec<_> = named.collect();
    let expected = [
        ("albums", "Repeated", false),
        ("plans/albums", "Built once", true),
    ];
    assert_eq!(named, expected);
    let problem = &found.problems[0].0;
    assert!(problem.starts_with(".rusty/plans/wrong.md: "), "{problem}");
}

/// The agent copies it, so it must be right.
#[test]
fn the_plan_in_the_skill_can_be_read() {
    let skill = include_str!("../../skills/built_in/long-build.md");
    let (_, plan) = skill.split_once("```markdown\n").expect("it is there");
    let (plan, _) = plan.split_once("```").expect("it ends");
    let plan = read(plan).expect("it is right");
    assert_eq!(plan.steps.len(), 2);
    assert!(plan.about.contains("**Decisions**"), "{}", plan.about);
    assert!(plan.steps.iter().all(|step| !step.proofs.is_empty()));
}
