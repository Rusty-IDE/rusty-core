//! The order in which skills follow each other.

use std::fs;

use super::{problems, BUILT_IN};
use crate::{
    protocol::{SkillName, WayOfWorking},
    skills::{after, find_skills, FoundSkills, WAYS_FILE},
    test_support::{new_folder, put},
};

fn with_ways(text: &str) -> FoundSkills {
    let folder = new_folder();
    put(folder.path(), WAYS_FILE, text);
    find_skills(folder.path())
}

fn read(ways: &[WayOfWorking]) -> Vec<String> {
    ways.iter().map(ToString::to_string).collect()
}

fn next(skill: &str, ways: &[WayOfWorking]) -> String {
    after(&SkillName(skill.into()), ways)
}

/// The built-in order and the built-in skills must fit together.
#[test]
fn a_project_that_says_nothing_has_the_usual_order() {
    let found = find_skills(new_folder().path());
    assert_eq!(problems(&found), [""; 0]);
    let first = "- New feature or large change: architecture, then design, then show the user the result and wait for \
                 their answer, then build, then refactor if it is needed";
    assert_eq!(read(&found.ways)[0], first);
    assert_eq!(found.ways.len(), 12);
    let last = read(&found.ways).pop();
    assert_eq!(last.as_deref(), Some("- Question: nothing more to open"));
    let named = read(&found.ways).join(" ");
    // These are work of their own, which nothing comes before or after. Nobody has to use a spec.
    let alone = ["guidelines", "workflow-author"];
    for skill in BUILT_IN
        .iter()
        .filter(|name| !alone.contains(name) && !name.starts_with("spec-"))
    {
        assert!(named.contains(skill), "{skill}");
    }
}

#[test]
fn a_project_decides_the_order_also_with_its_own_skills() {
    let folder = new_folder();
    let review = "---\nname: review\ndescription: Reads.\n---\nRead.";
    put(folder.path(), ".rusty/skills/review/SKILL.md", review);
    let text = "# Mine\nText - for people: build.\n\n- Feature: design,build , review if needed\n";
    put(folder.path(), WAYS_FILE, text);
    let found = find_skills(folder.path());
    assert_eq!(problems(&found), [""; 0]);
    let expected = "- Feature: design, then build, then review if it is needed";
    assert_eq!(read(&found.ways), [expected]);
}

#[test]
fn what_comes_next_is_told_for_each_way_a_skill_is_in() {
    let ways =
        with_ways("- A: design, ask me, build\n- B: fix, build\n- C: build, refactor if needed")
            .ways;
    let ask = "- A: show the user the result and wait for their answer, then build";
    assert_eq!(next("design", &ways), ask);
    let expected =
        "- A: nothing more to open\n- B: nothing more to open\n- C: refactor if it is needed";
    assert_eq!(next("build", &ways), expected);
    assert_eq!(next("guidelines", &ways), "");
}

#[test]
fn a_wrong_line_is_named_and_the_others_count() {
    let found = with_ways("- A: desing, build\n- B\n- C: build\n- D:\n");
    assert_eq!(read(&found.ways), ["- C: build"]);
    let expected = [
        ".rusty/ways-of-working.md: \"A: desing, build\": there is no skill \"desing\"",
        ".rusty/ways-of-working.md: \"B\": it needs a \":\" between the kind of request and the skills",
        ".rusty/ways-of-working.md: \"D:\": there is no skill \"\"",
    ];
    assert_eq!(problems(&found), expected);
}

#[test]
fn a_file_that_cannot_be_read_is_told_and_the_usual_order_counts() {
    let folder = new_folder();
    fs::create_dir_all(folder.path().join(WAYS_FILE)).expect("it is writable");
    let found = find_skills(folder.path());
    assert_eq!(found.ways.len(), 12);
    assert!(found.problems[0]
        .0
        .starts_with(".rusty/ways-of-working.md: "));
}
