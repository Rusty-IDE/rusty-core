//! Programs of this Mac: one it compiles here, and one of Apple.

use std::{fs, path::Path, process::Command};

use serde_json::json;
use tempfile::TempDir;

use super::{assert_has, refused, seen, seen_in};
use crate::test_support::new_folder;

const SOURCE: &str = include_str!("programs/greet.c");

/// A folder with the test program, built with these options.
fn built(options: &[&str]) -> TempDir {
    let folder = new_folder();
    fs::write(folder.path().join("greet.c"), SOURCE).expect("it is ours");
    run(
        folder.path(),
        "cc",
        &[&["-O1", "greet.c", "-o", "program"], options].concat(),
    );
    folder
}

fn run(folder: &Path, program: &str, options: &[&str]) {
    let mut command = Command::new(program);
    let status = command.args(options).current_dir(folder).status();
    assert!(status.expect("the tools of Xcode are there").success());
}

/// Looks at this architecture of the test program.
async fn look(folder: &TempDir, architecture: &str, show: &str, find: &str) -> String {
    let arguments =
        json!({"path": "program", "architecture": architecture, "show": show, "find": find});
    seen_in(folder.path(), arguments).await
}

#[tokio::test]
async fn both_architectures_are_read() {
    let folder = built(&["-arch", "arm64", "-arch", "x86_64"]);
    for (one, call) in [("arm64", " bl 0x"), ("x86_64", " call 0x")] {
        let overview = look(&folder, one, "overview", "").await;
        assert_has(
            &overview,
            &[&format!("Mac executable for {one}\n"), ", _main\n"],
        );
        assert_has(
            &overview,
            &["for each of: x86_64, arm64\n", "- /usr/lib/libSystem.B"],
        );
        let names = look(&folder, one, "names", "").await;
        assert_has(
            &names,
            &["used: _puts of /usr/lib/libSystem.B", "function: _greet"],
        );
        let code = look(&folder, one, "code", "run_greeting").await;
        assert_has(&code, &["_run_greeting:\n", call, "  ; _greet\n"]);
        let puts = look(&folder, one, "uses", "_puts").await;
        assert_has(&puts, &["in _greet+0x", call, "  ; _puts"]);
        assert_eq!(puts.lines().count(), 1, "the way there is no use: {puts}");
        let hello = look(&folder, one, "uses", "hello from").await;
        assert_has(
            &hello,
            &["in _greet+0x", "; \"hello from the test program\""],
        );
    }
}

#[tokio::test]
async fn an_architecture_that_is_not_there_is_refused() {
    let folder = built(&["-arch", "arm64", "-arch", "x86_64"]);
    let other = json!({"path": "program", "show": "overview", "architecture": "riscv64"});
    let text = refused(folder.path(), other).await;
    assert_eq!(text, "There is no riscv64 in it, only x86_64 and arm64.");
}

#[tokio::test]
async fn jumps_inside_a_function_are_no_uses_of_it() {
    let folder = built(&[]);
    let arguments = json!({"path": "program", "show": "uses", "find": "greet"});
    let uses = seen_in(folder.path(), arguments).await;
    assert_has(&uses, &["in _run_greeting+0x", "  ; _greet\n"]);
    assert!(!uses.contains("; _greet+"), "{uses}");
}

#[tokio::test]
async fn functions_are_found_after_their_names_were_removed() {
    let folder = built(&[]);
    run(folder.path(), "strip", &["program"]);
    let arguments = json!({"path": "program", "show": "uses", "find": "hello from"});
    let text = seen_in(folder.path(), arguments).await;
    assert_has(
        &text,
        &["in function_1000", "+0x", "\"hello from the test program\""],
    );
}

#[tokio::test]
async fn a_part_that_was_not_linked_is_refused() {
    let folder = built(&[]);
    run(folder.path(), "cc", &["-c", "greet.c", "-o", "part.o"]);
    let arguments = json!({"path": "part.o", "show": "overview"});
    assert_has(
        &refused(folder.path(), arguments).await,
        &["not linked yet"],
    );
}

#[tokio::test]
async fn a_program_of_apple_can_be_followed() {
    let ls = fs::read("/bin/ls").expect("every Mac has it");
    let usage = seen(&ls, "uses", "usage: ls").await;
    assert_eq!(usage.lines().count(), 1, "{usage}");
    let function = usage
        .trim_start_matches("in function_")
        .split('+')
        .next()
        .unwrap_or_default();
    let code = seen(&ls, "code", &format!("0x{function}")).await;
    assert_has(&code, &["usage: ls", "  ; _fprintf\n", "  ; _exit"]);
}

#[tokio::test]
async fn the_arm_of_apples_own_programs_has_its_name() {
    let ls = fs::read("/bin/ls").expect("every Mac has it");
    assert_has(
        &seen(&ls, "overview", "").await,
        &["for each of: x86_64, arm64e"],
    );
}

#[tokio::test]
async fn long_answers_come_in_parts() {
    let ssh = fs::read("/usr/bin/ssh").expect("every Mac has it");
    let folder = new_folder();
    fs::write(folder.path().join("ssh"), ssh).expect("it is ours");
    let first = seen_in(folder.path(), json!({"path": "ssh", "show": "names"})).await;
    assert_has(
        &first,
        &["more. Use find to see fewer, or skip 100 to go on.]"],
    );
    let second = json!({"path": "ssh", "show": "names", "skip": 100});
    let second = seen_in(folder.path(), second).await;
    assert!(
        first.lines().take(100).all(|line| !second.contains(line)),
        "{second}"
    );
}
