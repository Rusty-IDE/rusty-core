//! Changing files on disk: all of them or none.

use std::{fs, path::Path};

use super::project::{delete, holds, names, text_of, virtual_files, write};
use crate::{
    protocol::Fact,
    test_support::{path, project, put, run_scope},
    tools::{ChangeRefused, Expected, FileContent, FileError, Files},
};

#[tokio::test]
async fn several_files_are_created_changed_and_deleted_in_one_call() {
    let (_folder, files) = project(&[("old.rs", "old"), ("gone.rs", "gone")]);
    let changes = [
        write("new/deep/file.rs", "new", Expected::Missing),
        write("old.rs", "newer", holds("old")),
        delete("gone.rs", "gone"),
    ];
    let facts = files
        .change(&changes, &run_scope())
        .await
        .expect("every file is as expected");
    let changed = |name: &str, text: &str| Fact::FileChanged {
        path: path(name),
        version: FileContent::new(text.into()).version,
    };
    let deleted = Fact::FileDeleted {
        path: path("gone.rs"),
    };
    let expected = [
        changed("new/deep/file.rs", "new"),
        changed("old.rs", "newer"),
        deleted,
    ];
    assert_eq!(facts, expected);
    assert_eq!(text_of(&files, "new/deep/file.rs").await, Ok("new".into()));
    assert_eq!(text_of(&files, "old.rs").await, Ok("newer".into()));
    assert_eq!(text_of(&files, "gone.rs").await, Err(FileError::NotFound));
}

#[tokio::test]
async fn one_problem_stops_every_change_and_every_problem_is_reported() {
    let (_folder, files) = project(&[("good.rs", "good"), ("changed.rs", "by someone else")]);
    let changes = [
        write("good.rs", "better", holds("good")),
        write("changed.rs", "mine", holds("before")),
        write("changed.rs", "again", holds("by someone else")),
        write("good.rs/inside", "x", Expected::Missing),
        delete("missing.rs", "x"),
    ];
    let refused = files
        .change(&changes, &run_scope())
        .await
        .expect_err("some files are not as expected");
    let names: Vec<_> = refused
        .problems
        .iter()
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(
        names,
        ["changed.rs", "changed.rs", "good.rs/inside", "missing.rs"]
    );
    assert_eq!(refused.problems[0].1, FileError::OutOfDate);
    assert_eq!(refused.problems[3].1, FileError::NotFound);
    assert_eq!(text_of(&files, "good.rs").await, Ok("good".into()));
}

#[tokio::test]
async fn a_new_file_never_replaces_one_that_exists() {
    let (_folder, files) = project(&[("a.rs", "here")]);
    let result = files
        .change(&[write("a.rs", "new", Expected::Missing)], &run_scope())
        .await;
    let refused = result.expect_err("it exists");
    assert_eq!(refused.problems, [(path("a.rs"), FileError::OutOfDate)]);
}

#[cfg(unix)]
fn mode(file: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(file).expect("it exists").permissions().mode() & 0o777
}

#[cfg(unix)]
fn set_mode(file: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(mode)).expect("the file is ours");
}

#[tokio::test]
#[cfg(unix)]
async fn an_executable_stays_one_and_a_new_file_is_like_any_other() {
    let (folder, files) = project(&[("run.sh", "old")]);
    set_mode(&folder.path().join("run.sh"), 0o755);
    put(folder.path(), "by-another-program", "");
    let changes = [
        write("run.sh", "new", holds("old")),
        write("new.txt", "new", Expected::Missing),
    ];
    files
        .change(&changes, &run_scope())
        .await
        .expect("every file is as expected");
    assert_eq!(mode(&folder.path().join("run.sh")), 0o755);
    let usual = mode(&folder.path().join("by-another-program"));
    assert_eq!(mode(&folder.path().join("new.txt")), usual);
}

#[tokio::test]
#[cfg(unix)]
async fn changes_are_undone_when_a_later_one_fails() {
    let (folder, files) = project(&[("a.rs", "a"), ("locked/b.rs", "b")]);
    set_mode(&folder.path().join("locked"), 0o555);
    let changes = [
        write("a.rs", "changed", holds("a")),
        write("new.rs", "new", Expected::Missing),
        delete("locked/b.rs", "b"),
    ];
    let refused = files
        .change(&changes, &run_scope())
        .await
        .expect_err("the folder is locked");
    set_mode(&folder.path().join("locked"), 0o755);
    assert_eq!(refused.problems.len(), 1);
    assert_eq!(refused.problems[0].0, path("locked/b.rs"));
    assert_eq!(text_of(&files, "a.rs").await, Ok("a".into()));
    let left = ["a.rs", "locked/", "locked/b.rs"];
    assert_eq!(names(&files, ".", 2, &[]).await, left);
}

#[tokio::test]
#[cfg(unix)]
async fn a_change_through_a_link_changes_the_real_file() {
    let (folder, files) = project(&[("real.rs", "old")]);
    let link = folder.path().join("link.rs");
    std::os::unix::fs::symlink(folder.path().join("real.rs"), &link).expect("it is new");
    files
        .change(&[write("link.rs", "new", holds("old"))], &run_scope())
        .await
        .expect("it is as expected");
    assert!(link.is_symlink());
    assert_eq!(text_of(&files, "real.rs").await, Ok("new".into()));
}

#[tokio::test]
async fn of_two_changes_at_the_same_moment_only_one_is_made() {
    let (_folder, files) = project(&[("a.rs", "0")]);
    for round in 0..20 {
        let before = round.to_string();
        let next = (round + 1).to_string();
        let change = [write("a.rs", &next, holds(&before))];
        // Each change works on a thread of its own.
        let scope = run_scope();
        let (one, two) = tokio::join!(files.change(&change, &scope), files.change(&change, &scope));
        let made = [one.is_ok(), two.is_ok()];
        assert_eq!(made.iter().filter(|made| **made).count(), 1);
    }
}

#[tokio::test]
async fn what_belongs_to_git_is_never_changed() {
    let (folder, files) = project(&[("a.rs", "a"), (".git/config", "c"), ("sub/.git", "s")]);
    let in_memory = virtual_files(&folder, &files);
    let mut table = vec![
        write(".git/hooks/pre-commit", "run", Expected::Missing),
        write(".git/config", "new", holds("c")),
        delete("sub/.git", "s"),
        write("new/.GIT/config", "new", Expected::Missing),
    ];
    #[cfg(unix)]
    {
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(folder.path().join(".git"), link).expect("it is new");
        table.push(write("link/config", "new", holds("c")));
    }
    for change in table {
        let changes = [write("a.rs", "new", holds("a")), change];
        let problems = vec![(changes[1].path().clone(), FileError::BelongsToGit)];
        let expected = Err(ChangeRefused { problems });
        assert_eq!(files.change(&changes, &run_scope()).await, expected);
        let kept = in_memory.change(&changes, &run_scope()).await;
        assert_eq!(kept, expected);
    }
    assert_eq!(text_of(&files, "a.rs").await, Ok("a".into()));
    let ordinary = [write(".gitignore", "x", Expected::Missing)];
    assert!(files.change(&ordinary, &run_scope()).await.is_ok());
    drop(folder);
}
