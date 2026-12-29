//! Virtual mode: changes are seen everywhere, and never written.

use std::{collections::BTreeMap, fs};

use super::project::{delete, holds, names, places, text_of, virtual_files, write};
use crate::{
    test_support::{path, project, put, run_scope},
    tools::{ChoiceError, Decision, Decisions, Expected, FileError, Files, Since},
};

#[tokio::test]
async fn changes_are_seen_by_reading_listing_and_searching_but_not_on_disk() {
    let texts = [("a.rs", "needle"), ("gone.rs", "needle")];
    let (folder, disk) = project(&texts);
    let files = virtual_files(&folder, &disk);
    let changes = [
        write("a.rs", "one\nneedle", holds("needle")),
        write("new/deep/b.rs", "needle", Expected::Missing),
        delete("gone.rs", "needle"),
    ];
    files
        .change(&changes, &run_scope())
        .await
        .expect("every file is as expected");

    assert_eq!(text_of(&files, "a.rs").await, Ok("one\nneedle".into()));
    assert_eq!(text_of(&files, "gone.rs").await, Err(FileError::NotFound));
    assert_eq!(
        places(&files, "needle").await,
        ["a.rs:2", "new/deep/b.rs:1"]
    );
    assert_eq!(names(&files, ".", 1, &[]).await, ["a.rs", "new/"]);
    assert_eq!(
        names(&files, "new", 2, &[]).await,
        ["new/deep/", "new/deep/b.rs"]
    );

    assert_eq!(places(&disk, "needle").await, ["a.rs:1", "gone.rs:1"]);
}

#[tokio::test]
async fn several_changes_of_a_file_become_one_and_can_be_made_for_real() {
    let (folder, disk) = project(&[("a.rs", "0"), ("back.rs", "x"), ("gone.rs", "g")]);
    let files = virtual_files(&folder, &disk);
    let steps = [
        write("a.rs", "1", holds("0")),
        write("a.rs", "2", holds("1")),
        write("short-lived.rs", "x", Expected::Missing),
        delete("short-lived.rs", "x"),
        delete("back.rs", "x"),
        write("back.rs", "y", Expected::Missing),
        delete("gone.rs", "g"),
        write("new/n.rs", "n", Expected::Missing),
    ];
    for step in steps {
        let changed = files.change(&[step], &run_scope()).await;
        changed.expect("it is as expected");
    }
    // As after a crash.
    let later = virtual_files(&folder, &disk);
    assert_eq!(text_of(&later, "a.rs").await, Ok("2".into()));
    let waiting = later.waiting().await.expect("the files can be read");
    let waiting = waiting.iter().map(|file| (file.path.as_str(), file.since));
    let expected = ["a.rs", "back.rs", "gone.rs", "new/n.rs"].map(|name| (name, Since::Nothing));
    assert_eq!(waiting.collect::<Vec<_>>(), expected);

    let made = later.make_real(&Decisions::new()).await;
    assert_eq!(made.expect("nobody changed the files").done.len(), 4);
    assert_eq!(text_of(&disk, "a.rs").await, Ok("2".into()));
    assert_eq!(text_of(&disk, "back.rs").await, Ok("y".into()));
    assert_eq!(text_of(&disk, "gone.rs").await, Err(FileError::NotFound));
    assert_eq!(text_of(&disk, "new/n.rs").await, Ok("n".into()));
    // Asking again does nothing.
    let again = later.make_real(&Decisions::new()).await;
    assert_eq!(again, Ok(crate::tools::Settled::default()));
}

#[tokio::test]
async fn one_undecided_file_holds_back_all_of_them() {
    let (folder, disk) = project(&[("a.rs", "0"), ("b.rs", "0")]);
    let files = virtual_files(&folder, &disk);
    let changes = [
        write("a.rs", "1", holds("0")),
        write("b.rs", "1", holds("0")),
    ];
    let changed = files.change(&changes, &run_scope()).await;
    changed.expect("they are as expected");
    put(folder.path(), "a.rs", "by the user");
    let refused = files.make_real(&Decisions::new()).await;
    assert_eq!(refused, Err(ChoiceError::NotDecided(vec![path("a.rs")])));
    assert_eq!(text_of(&disk, "b.rs").await, Ok("0".into()));
    // A file nobody else changed can be left out too.
    let decisions = [("a.rs", Decision::Overwrite), ("b.rs", Decision::Leave)];
    let decisions = BTreeMap::from(decisions.map(|(name, decision)| (path(name), decision)));
    let made = files.make_real(&decisions).await.expect("it is decided");
    assert_eq!(
        (made.done, made.left),
        (vec![path("a.rs")], vec![path("b.rs")])
    );
    assert_eq!(text_of(&disk, "a.rs").await, Ok("1".into()));
    assert_eq!(text_of(&disk, "b.rs").await, Ok("0".into()));
}

#[tokio::test]
async fn it_refuses_what_the_disk_would_refuse() {
    let (folder, disk) = project(&[("a.rs", "0")]);
    let files = virtual_files(&folder, &disk);
    let changes = [
        write("b.rs", "1", Expected::Missing),
        write("a.rs", "1", holds("old")),
    ];
    let refused = files.change(&changes, &run_scope()).await;
    refused.expect_err("one file is not as expected");
    assert!(files.is_empty());
}

#[tokio::test]
async fn a_change_that_cannot_be_saved_is_not_made() {
    let (folder, disk) = project(&[("a.rs", "0")]);
    let files = virtual_files(&folder, &disk);
    fs::write(folder.path().join(".rusty"), "in the way").expect("the folder is ours");
    let changed = files
        .change(&[write("a.rs", "1", holds("0"))], &run_scope())
        .await;
    changed.expect_err("there is no folder to save it in");
    assert!(files.is_empty());
    assert_eq!(text_of(&files, "a.rs").await, Ok("0".into()));
}

#[tokio::test]
async fn damaged_changes_are_an_error_and_not_nothing() {
    let (folder, disk) = project(&[(".rusty/virtual.json", "[{")]);
    let saved_in = folder.path().join(".rusty/virtual.json");
    let opened = crate::tools::VirtualFiles::open(&saved_in, disk);
    assert!(matches!(opened.err(), Some(FileError::Unavailable(_))));
}

#[cfg(unix)]
#[tokio::test]
async fn a_folder_that_became_a_link_to_git_is_not_written_to() {
    let (folder, disk) = project(&[(".git/config", "c")]);
    let files = virtual_files(&folder, &disk);
    let change = write("sub/hook", "run", Expected::Missing);
    let changed = files.change(&[change], &run_scope()).await;
    changed.expect("there is no such folder yet");
    let (git, link) = (folder.path().join(".git"), folder.path().join("sub"));
    std::os::unix::fs::symlink(&git, link).expect("it is new");
    let made = files.make_real(&Decisions::new()).await;
    assert!(matches!(made, Err(ChoiceError::Failed(_))), "{made:?}");
    assert!(!git.join("hook").exists());
}
