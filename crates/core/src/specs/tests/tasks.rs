//! The tasks.

use super::*;

const TASKS: &str = "\
# Tasks

## Phase 1: Store

- [x] **T1** Store it (the name). R1 (C1)
  Files: `gone.rs`
  Check: `test store`
- [ ] **T2** Show it. R1 (C2–C3), R2 (C4) after T1
  Files: `src/list.rs`, `src/row.rs` (new)
  Check: `test list` in web and `test row`, it shows `ok`
- [ ] **T3** Sort it. R2 (C4) after T1, T2
  Files: `src/row.rs`
  Check: `test row`
";

/// The specs are beside the folder with the code.
fn found(tasks: &str) -> Found {
    let folder = new_folder();
    for file in ["app/src/list.rs", "app/web/index.html"] {
        put(folder.path(), file, "");
    }
    let project = Project {
        place: folder.path(),
        has_program: &|program, _| program == "test",
    };
    task_problems(&Task::read(tasks), &[1, 2, 3, 4], &project)
}

#[test]
fn a_task_says_what_it_needs() {
    let tasks = Task::read(TASKS);
    let second = &tasks[1];
    assert_eq!(second.id(), "T2");
    assert_eq!(second.criteria().into_iter().collect::<Vec<_>>(), [2, 3, 4]);
    assert_eq!(second.after(), ["T1"]);
    let files: Vec<_> = second.files().iter().map(|file| file.is_new).collect();
    assert_eq!(files, [false, true]);
    assert_eq!(tasks[2].after(), ["T1", "T2"]);
}

#[test]
fn good_tasks_have_no_mistakes() {
    assert_eq!(found(TASKS), Found::default());
}

#[test]
fn each_mistake_in_the_tasks_is_named() {
    for (good, bad, expected) in [
        ("(C2–C3)", "(C2)", "No task names C3"),
        (
            "R2 (C4) after T1, T2",
            "R2 (C9) after T1, T2",
            "A task names C9",
        ),
        ("**T3**", "**T2**", "T2 is there twice"),
        ("**T3** ", "", "has no name"),
        ("R1 (C2–C3), R2 (C4) after T1", "", "T2 names no criterion"),
        ("after T1\n", "after T3\n", "T2 comes after T3"),
        (
            "`src/list.rs`",
            "`src/lost.rs`",
            "T2: src/lost.rs does not exist",
        ),
        ("  Check: `test row`\n", "", "T3 has no command"),
        ("`test list`", "`test 'list`", "cannot be read"),
    ] {
        assert!(TASKS.contains(good), "{good}");
        let found = found(&TASKS.replacen(good, bad, 1)).mistakes;
        assert!(
            found.iter().any(|one| one.contains(expected)),
            "{expected}: {found:?}"
        );
    }
    assert_eq!(found("# Tasks\n").mistakes.len(), 1);
}

#[test]
fn a_large_task_and_an_unknown_program_are_only_hints() {
    let tasks = TASKS.replace(
        "`src/row.rs` (new)",
        "`1` (new), `2` (new), `3` (new), `src/row.rs` (new)",
    );
    let found = found(&tasks.replace("`test row`\n", "`jest row`\n"));
    assert_eq!(found.mistakes, [""; 0]);
    assert!(found.hints[0].contains("changes 5 files"), "{found:?}");
    assert!(found.hints[1].contains("jest was not found"), "{found:?}");
}

#[test]
fn only_the_box_of_the_task_is_ticked() {
    let text = TASKS.replace('\n', "\r\n");
    let tasks = Task::read(&text);
    let after = ticked(&text, &tasks[1]).expect("it is there");
    assert_eq!(after, text.replace("[ ] **T2**", "[x] **T2**"));
    assert_eq!(ticked(&after, &tasks[1]), None);
}
