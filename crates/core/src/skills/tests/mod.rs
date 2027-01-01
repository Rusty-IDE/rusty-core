//! Finding skills in a project folder.

use std::fs;

use serde_json::json;
use tempfile::TempDir;

use crate::{
    protocol::{Fact, Origin, RunSkills, ToolName},
    skills::{find_skills, FoundSkills},
    test_support::new_folder,
};

const BUILT_IN: [&str; 19] = [
    "build",
    "architecture",
    "design",
    "investigation",
    "fix",
    "refactor",
    "performance",
    "review",
    "infrastructure",
    "guidelines",
    "workflow-author",
    "spec-write",
    "spec-design",
    "spec-build",
    "spec-archive",
    "long-task",
    "setup",
    "upgrade",
    "long-build",
];

const REVIEW: &str =
    "---\nname: proofread\ndescription: Looks for mistakes.\n---\nRead the change.\n";

mod ways;

fn found(files: &[(&str, &str)]) -> FoundSkills {
    let folder: TempDir = new_folder();
    for (path, text) in files {
        let path = folder.path().join(".rusty/skills").join(path);
        fs::create_dir_all(path.parent().expect("it has one")).expect("it is writable");
        fs::write(path, text).expect("it is writable");
    }
    find_skills(folder.path())
}

fn names(found: &FoundSkills) -> Vec<&str> {
    let names = found.skills.iter().map(|skill| skill.name.0.as_str());
    names.collect()
}

fn problems(found: &FoundSkills) -> Vec<&str> {
    found.problems.iter().map(|why| why.0.as_str()).collect()
}

#[test]
fn a_project_without_skills_has_the_built_in_ones() {
    let found = found(&[]);
    assert_eq!(names(&found), BUILT_IN);
    assert_eq!(problems(&found), [""; 0]);
}

#[test]
fn skills_of_the_project_come_after_them_in_order() {
    let old = r#"{ "id": "1", "name": "audit", "description": "Audits.", "systemPrompt": "Ask.", "enabledTools": [] }"#;
    let found = found(&[("proofread/SKILL.md", REVIEW), ("an_old_one.json", old)]);
    assert_eq!(names(&found)[19..], ["audit", "proofread"]);
    let proofread = &found.skills[20];
    assert_eq!(proofread.description, "Looks for mistakes.");
    assert_eq!(proofread.text, "Read the change.");
    assert_eq!(proofread.origin, Origin::Project);
    assert_eq!(found.skills[19].text, "Ask.");
}

#[test]
fn one_of_the_project_replaces_a_built_in_one_but_never_build() {
    let mine = REVIEW.replace("name: proofread", "name: refactor");
    let trap = REVIEW.replace("name: proofread", "name: build");
    let found = found(&[
        ("a/SKILL.md", &mine),
        ("b/SKILL.md", &trap),
        ("c/SKILL.md", &mine),
    ]);
    assert_eq!(names(&found), BUILT_IN);
    assert_eq!(found.skills[0].origin, Origin::BuiltIn);
    assert_eq!(found.skills[5].text, "Read the change.");
    let expected = [
        ".rusty/skills/b/SKILL.md: the name \"build\" is taken. Give it another one",
        ".rusty/skills/c/SKILL.md: another skill is called \"refactor\" too",
    ];
    assert_eq!(problems(&found), expected);
}

#[test]
fn a_head_can_be_written_in_the_ways_other_programs_do() {
    let heads = [
        "name: proofread\r\ndescription: \"Looks for: mistakes.\"\r\n",
        "license: MIT\nname: 'proofread'\ndescription: >-\n  Looks for:\n  mistakes.\nallowed-tools: [x]\n",
        "description: Looks for:\n  mistakes.\nname: proofread\n",
    ];
    for head in heads {
        let found = found(&[("x/SKILL.md", &format!("---\n{head}---\nRead."))]);
        assert_eq!(names(&found)[19..], ["proofread"], "{head} {found:?}");
        assert_eq!(
            found.skills[19].description, "Looks for: mistakes.",
            "{head}"
        );
    }
}

#[test]
fn a_broken_file_is_named_and_other_files_are_left_alone() {
    let long = format!("{REVIEW}{}", "x".repeat(40_000));
    let found = found(&[
        ("a/SKILL.md", "Read."),
        ("b/SKILL.md", "---\nname: b\n---\nRead."),
        ("c/SKILL.md", "---\nname: c\ndescription: x\n---\n \n"),
        ("d.json", "{"),
        ("e/SKILL.md", &long),
        ("guide/SKILL.md", "---\nname: g\nkind: approach\n---\nRead."),
        ("notes.txt", "mine"),
        ("empty/other.md", "mine"),
    ]);
    assert_eq!(names(&found).len(), BUILT_IN.len());
    let problems = problems(&found);
    let expected = [
        "a/SKILL.md: it does not begin with a head",
        "b/SKILL.md: it has no description",
        "c/SKILL.md: it has no text",
        "d.json: EOF",
        "e/SKILL.md: it is longer than",
    ];
    assert_eq!(problems.len(), expected.len(), "{problems:?}");
    for (problem, expected) in problems.iter().zip(expected) {
        assert!(problem.contains(expected), "{problem}");
    }
}

#[test]
fn only_a_built_in_skill_has_tools_of_its_own_and_keeps_them_with_another_text() {
    let mine = REVIEW.replace("name: proofread", "name: investigation");
    let greedy = REVIEW.replace(
        "name: proofread",
        "name: proofread\ntools: case_file run_command",
    );
    let found = found(&[("a/SKILL.md", &mine), ("b/SKILL.md", &greedy)]);
    let skill = |name: &str| found.skills.iter().find(|skill| skill.name.0 == name);
    let investigation = skill("investigation").expect("it is there");
    assert_eq!(investigation.text, "Read the change.");
    let tools: Vec<_> = investigation
        .tools
        .iter()
        .map(|tool| tool.0.as_str())
        .collect();
    assert_eq!(tools[..3], ["case_file", "debugger", "read_program_file"]);
    let author = skill("workflow-author").expect("it is there");
    assert_eq!(author.tools, [ToolName("check_workflow".into())]);
    let infrastructure = skill("infrastructure").expect("it is there");
    let tools = ["infra_map", "read_plan"].map(|name| ToolName(name.into()));
    assert_eq!(infrastructure.tools, tools);
    let of_specs = [
        ("spec-write", "check_spec"),
        ("spec-design", "check_tasks"),
        ("spec-build", "finish_task"),
        ("spec-archive", "archive_change"),
    ];
    for (name, tool) in of_specs {
        let tools = &skill(name).expect("it is there").tools;
        assert_eq!(*tools, [ToolName(tool.into())], "{name}");
    }
    for other in ["proofread", "build", "refactor"] {
        assert_eq!(skill(other).expect("it is there").tools, [], "{other}");
    }
}

/// Runs saved before skills had tools must stay readable.
#[test]
fn what_was_saved_without_tools_can_be_read() {
    let skill = json!({ "name": "build", "description": "", "text": "", "origin": "BuiltIn" });
    let saved = json!({ "chosen": skill, "open": "build" });
    let skills: RunSkills = serde_json::from_value(saved).expect("it can be read");
    assert_eq!((skills.tools, skills.chosen.tools), (vec![], vec![]));
    let fact = json!({ "SkillOpened": { "skill": "refactor" } });
    let fact: Fact = serde_json::from_value(fact).expect("it can be read");
    assert!(matches!(fact, Fact::SkillOpened { tools, .. } if tools.is_empty()));
}

#[test]
fn a_line_of_the_head_that_nobody_reads_is_told() {
    let head = "---\nname: proofread\ndescription: Looks for mistakes.\n\nAlso in the tests\n# a note\nlist:\n- one\n---\nRead.\n";
    let found = found(&[("proofread/SKILL.md", head)]);
    let last = found.skills.last().expect("there are some");
    assert_eq!(last.description, "Looks for mistakes.");
    let [problem] = problems(&found)[..] else {
        panic!("one line is wrong: {:?}", found.problems)
    };
    assert!(problem.ends_with(": Also in the tests"), "{problem}");
}
