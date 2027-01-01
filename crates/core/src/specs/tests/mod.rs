//! What is understood of the files of a change, and which mistakes are found.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use super::*;
use crate::test_support::{new_folder, put};

mod tasks;

const SPEC: &str = "\
# Albums

## Why
To find photos.

## What changes
Albums.

## Requirements

### R1: Albums have a name
Capability: photo-albums (adds \"Album names\")
Capability: search (changes \"Find photos\", removes \"Old search\")
Each album has a name.

- C1: WHEN the user saves an album without a name
  THEN nothing is saved.
- C3: WHEN the user looks THEN it is there.

### R2: They are shown
Capability: photo-albums (adds \"Album list\")
There is a list.

- C2: WHEN the list is open THEN each album is in it.

## Out of scope
## Assumptions
## Open questions
None.
";

const SEARCH: &str = "\
# Search

Purpose: Find things.

## Requirements

### Find photos
Old text.

#### Scenarios
- WHEN x THEN y.

### Old search
Gone soon.

### Other
Stays.
";

fn capabilities() -> BTreeMap<String, String> {
    BTreeMap::from([("search".into(), SEARCH.into())])
}

fn mistakes(spec: &str) -> Vec<String> {
    spec_problems(&Spec::read(spec), &capabilities()).mistakes
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 2).expect("there is such a day")
}

#[test]
fn a_good_spec_has_no_mistakes() {
    let spec = Spec::read(SPEC);
    assert_eq!(spec_problems(&spec, &capabilities()), Found::default());
    assert_eq!(
        spec.criteria(),
        [1, 3, 2],
        "a later one may stand further up"
    );
    assert!(spec.requirements[0].criteria[0]
        .text
        .ends_with("nothing is saved."));
}

#[test]
fn each_mistake_in_a_spec_is_named() {
    for (good, bad, expected) in [
        ("# Albums\n", "", "It has no title"),
        ("## Why\n", "", "\"## Why\" is missing"),
        ("### R2:", "### R3:", "R2 is missing"),
        ("- C3:", "- C2:", "C2 is there twice"),
        ("- C2: WHEN", "- WHEN", "has no number, such as C1"),
        ("THEN it is there", "it is there", "C3 has no WHEN and THEN"),
        ("There is a list.\n", "", "R2 does not say"),
        ("(adds \"Album list\")", "(the list)", "has another form"),
        (
            "photo-albums (adds \"Album l",
            "../x (adds \"Album l",
            "has another form",
        ),
        (
            "\"Find photos\"",
            "\"Find pictures\"",
            "It has \"Find photos\", \"Old search\", \"Other\"",
        ),
        (
            "changes \"Find",
            "adds \"Find",
            "has \"Find photos\" already",
        ),
    ] {
        assert!(SPEC.contains(good), "{good}");
        let found = mistakes(&SPEC.replace(good, bad));
        assert!(
            found.iter().any(|one| one.contains(expected)),
            "{expected}: {found:?}"
        );
    }
    assert!(mistakes("").len() > 7);
}

#[test]
fn what_may_be_meant_is_only_a_hint() {
    let spec = SPEC
        .replace("it is there", "it is found quickly")
        .replace("None.", "- Which color?");
    let found = spec_problems(&Spec::read(&spec), &capabilities());
    assert_eq!(found.mistakes, [""; 0]);
    assert!(
        found.hints[0].starts_with("C3 says \"quickly\""),
        "{found:?}"
    );
    assert!(found.hints[1].contains("open questions"));
}

#[test]
fn requirements_become_a_part_of_a_capability() {
    let spec = Spec::read(SPEC);
    let changed = Changed {
        by: "0001-albums",
        day: day(),
    };
    let first = &spec.requirements[0];
    let mut text = SEARCH.to_owned();
    for becomes in first.becomes.iter().flatten().skip(1) {
        text = with_requirement(&text, first, becomes, &changed).expect("it fits");
    }
    let expected = "\
# Search

Purpose: Find things.

## Requirements

### Find photos
Each album has a name.

#### Scenarios
- WHEN the user saves an album without a name
  THEN nothing is saved.
- WHEN the user looks THEN it is there.

_Changed by 0001-albums (2027-01-02)._

### Other
Stays.
";
    assert_eq!(text, expected);
    let adds = first.becomes[0].as_ref().expect("it can be read");
    let text = with_requirement("# Photos\n", first, adds, &changed).expect("it fits");
    assert!(
        text.starts_with("# Photos\n\n### Requirement: Album names\nEach"),
        "{text}"
    );
    with_requirement(&text, first, adds, &changed).expect_err("it is there now");
}

#[test]
fn the_status_changes_with_its_history() {
    let text = "---\nid: \"1\"\nstatus: done\n---\n# A\nstatus: done\n\n## History\n- 2026-12-31 Created.\n\n## Notes\nMine.\n";
    let text = with_status(text, Status::Archived, day()).expect("it has one");
    let expected = "---\nid: \"1\"\nstatus: archived\n---\n# A\nstatus: done\n\n## History\n- 2026-12-31 Created.\n- 2027-01-02 Archived.\n\n## Notes\nMine.\n";
    assert_eq!(text, expected);
    let text = with_status("---\nstatus: planned\n---\n", Status::Building, day());
    let expected = "---\nstatus: building\n---\n\n## History\n- 2027-01-02 Building.\n";
    assert_eq!(text.as_deref(), Some(expected));
    assert_eq!(with_status("# A\n", Status::Done, day()), None);
}

#[test]
fn a_criterion_that_nobody_looked_at_is_open() {
    let text = "- C1–C3 — Met. See `a.rs`.\n- **C4**: not met, because x\n\n## For a person\n- C6: try it\n";
    let open = not_shown(text, &[1, 2, 3, 4, 5, 6]);
    assert_eq!(
        open,
        [
            "verification.md does not say anything about C5.",
            "**C4**: not met, because x"
        ]
    );
    assert_eq!(not_shown("", &[1]).len(), 1);
}
