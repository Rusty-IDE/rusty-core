//! What cannot be read, and what the model is told then.

use std::{fs, os::unix::fs::symlink};

use serde_json::json;

use super::{assert_has, refused, LINUX, WINDOWS};
use crate::test_support::new_folder;

#[tokio::test]
async fn a_file_that_is_no_program_is_not_shown() {
    let folder = new_folder();
    for (name, bytes) in [
        ("notes.txt", &b"the password is 1234"[..]),
        ("empty", b""),
        ("Main.class", b"\xCA\xFE\xBA\xBE\0\0\0\x41\0\x20\x0A\0\x02"),
        ("cut", &LINUX[..70]),
        ("cut.dll", &WINDOWS[..200]),
    ] {
        fs::write(folder.path().join(name), bytes).expect("it is ours");
        let text = refused(folder.path(), json!({"path": name, "show": "texts"})).await;
        assert!(!text.contains("1234"), "{text}");
    }
    let text = refused(
        folder.path(),
        json!({"path": "Main.class", "show": "texts"}),
    )
    .await;
    assert_has(&text, &["javap -c -p"]);
}

#[tokio::test]
async fn a_damaged_program_never_crashes() {
    let folder = new_folder();
    let file = folder.path().join("program");
    for program in [LINUX, WINDOWS] {
        for place in (0..program.len()).step_by(7) {
            let mut damaged = program.to_vec();
            damaged[place] ^= 0xFF;
            fs::write(&file, &damaged).expect("it is ours");
            for show in ["overview", "uses"] {
                let arguments = json!({"path": "program", "show": show, "find": "puts"});
                let outcome = super::look(folder.path(), arguments).await;
                assert!(
                    !format!("{outcome:?}").contains("panicked"),
                    "{place}: {outcome:?}"
                );
            }
        }
    }
}

#[tokio::test]
async fn only_files_of_the_workspace_are_read() {
    let (folder, other) = (new_folder(), new_folder());
    fs::write(other.path().join("program"), LINUX).expect("it is ours");
    symlink(other.path(), folder.path().join("link")).expect("it is ours");
    fs::create_dir(folder.path().join("Some.app")).expect("it is ours");
    let outside = json!({"path": "link/program", "show": "overview"});
    assert_has(
        &refused(folder.path(), outside).await,
        &["leads out of the workspace"],
    );
    let app = json!({"path": "Some.app", "show": "overview"});
    assert_has(&refused(folder.path(), app).await, &["Contents/MacOS"]);
    let missing = json!({"path": "missing", "show": "overview"});
    assert_has(
        &refused(folder.path(), missing).await,
        &["missing: No such file"],
    );
}

#[tokio::test]
async fn a_function_must_be_named() {
    let folder = new_folder();
    fs::write(folder.path().join("program"), WINDOWS).expect("it is ours");
    for (find, answer) in [
        ("", "Say with find"),
        ("nothing", "No function has a name with \"nothing\""),
        ("0xzz", "0xzz is no address"),
        ("0x180002010", "There is no code at 0x180002010"),
        (
            "e",
            "3 functions fit. Ask for one address:\n0x180001000 wide_text\n",
        ),
    ] {
        let arguments = json!({"path": "program", "show": "code", "find": find});
        assert_has(&refused(folder.path(), arguments).await, &[answer]);
    }
}
