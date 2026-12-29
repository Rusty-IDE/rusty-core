//! What tools change can be put back.

use std::fs;

use super::support::{bench, create, delete, replace};
use crate::{
    test_support::{path, put, run_scope},
    tools::{ChangedBy::Tool, ChoiceError, Decision, Files, Settled, Since},
};

#[tokio::test]
async fn everything_is_as_before() {
    let bench = bench(&[("a.rs", "a"), ("gone.rs", "gone"), ("same.rs", "same")]);
    let first = [
        replace("a.rs", "a", "a2"),
        create("new/b.rs", "b"),
        delete("gone.rs", "gone"),
    ];
    bench.tool(&first).await;
    bench.tool(&[replace("a.rs", "a2", "a3")]).await;
    let changed = [
        ("a.rs".into(), Tool, Since::Nothing),
        ("gone.rs".into(), Tool, Since::Nothing),
        ("new/b.rs".into(), Tool, Since::Nothing),
    ];
    assert_eq!(bench.changed().await, changed);
    let put_back = bench.put_back().await.expect("nobody else changed them");
    assert_eq!(
        put_back.done,
        [path("a.rs"), path("gone.rs"), path("new/b.rs")]
    );
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("gone.rs").as_deref(), Some("gone"));
    assert_eq!(bench.text("new/b.rs"), None);
    // Asking again does nothing.
    assert_eq!(bench.put_back().await, Ok(Settled::default()));
}

#[tokio::test]
async fn a_file_that_is_as_before_again_is_not_a_change() {
    let bench = bench(&[("a.rs", "a")]);
    bench
        .tool(&[replace("a.rs", "a", "b"), create("c.rs", "c")])
        .await;
    bench
        .tool(&[replace("a.rs", "b", "a"), delete("c.rs", "c")])
        .await;
    assert_eq!(bench.changed().await, []);
}

#[tokio::test]
async fn what_the_user_changed_afterwards_needs_a_decision() {
    let bench = bench(&[("a.rs", "a"), ("b.rs", "b")]);
    let changes = [
        replace("a.rs", "a", "a2"),
        replace("b.rs", "b", "b2"),
        create("c.rs", "c"),
    ];
    bench.tool(&changes).await;
    put(bench.folder.path(), "a.rs", "by the user");
    put(bench.folder.path(), "c.rs", "by the user");
    let open = ChoiceError::NotDecided(vec![path("a.rs"), path("c.rs")]);
    assert_eq!(bench.put_back().await, Err(open));
    assert_eq!(
        bench.text("b.rs").as_deref(),
        Some("b2"),
        "nothing was put back"
    );
    let decided = [("a.rs", Decision::Overwrite), ("c.rs", Decision::Leave)];
    let settled = bench.decide(&decided).await;
    assert_eq!(settled.done, [path("a.rs"), path("b.rs")]);
    assert_eq!(settled.left, [path("c.rs")]);
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("b.rs").as_deref(), Some("b"));
    assert_eq!(bench.text("c.rs").as_deref(), Some("by the user"));
}

#[tokio::test]
async fn what_the_user_changed_in_between_needs_a_decision_too() {
    let bench = bench(&[("a.rs", "a")]);
    bench.tool(&[replace("a.rs", "a", "a2")]).await;
    put(bench.folder.path(), "a.rs", "by the user");
    bench.tool(&[replace("a.rs", "by the user", "a3")]).await;
    bench.tool(&[replace("a.rs", "a3", "a4")]).await;
    assert_eq!(
        bench.changed().await,
        [("a.rs".into(), Tool, Since::ChangedByOthers)]
    );
}

#[tokio::test]
async fn a_change_that_is_refused_is_not_recorded() {
    let bench = bench(&[("a.rs", "a"), ("b.rs", "b")]);
    bench.tool(&[replace("a.rs", "a", "a2")]).await;
    // The first is possible, but not the second.
    let changes = [replace("b.rs", "b", "b2"), replace("a.rs", "a", "a3")];
    let refused = bench.files().change(&changes, &run_scope()).await;
    refused.expect_err("a.rs holds something else");
    assert_eq!(
        bench.changed().await,
        [("a.rs".into(), Tool, Since::Nothing)]
    );
    put(bench.folder.path(), "b.rs", "by the user");
    bench.put_back().await.expect("only a.rs is ours");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("b.rs").as_deref(), Some("by the user"));
}

#[tokio::test]
async fn hidden_files_and_folders_come_back_too() {
    let bench = bench(&[(".env", "KEY=1"), (".rusty/checks.toml", "old")]);
    let changes = [
        replace(".env", "KEY=1", ""),
        replace(".rusty/checks.toml", "old", "new"),
    ];
    bench.tool(&changes).await;
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text(".env").as_deref(), Some("KEY=1"));
    assert_eq!(bench.text(".rusty/checks.toml").as_deref(), Some("old"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_deleted_program_can_run_again() {
    use std::os::unix::fs::PermissionsExt;
    let bench = bench(&[("run.sh", "x")]);
    let file = bench.folder.path().join("run.sh");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("it is ours");
    bench.tool(&[delete("run.sh", "x")]).await;
    bench.put_back().await.expect("nobody else changed it");
    let mode = fs::metadata(&file)
        .expect("it is back")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}

#[cfg(unix)]
#[tokio::test]
async fn when_one_file_cannot_be_put_back_none_is() {
    use std::os::unix::fs::PermissionsExt;
    let bench = bench(&[("a.rs", "a"), ("locked/b.rs", "b")]);
    bench
        .tool(&[
            replace("a.rs", "a", "a2"),
            replace("locked/b.rs", "b", "b2"),
        ])
        .await;
    let locked = bench.folder.path().join("locked");
    let lock = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode));
    lock(0o555).expect("it is ours");
    let refused = bench.put_back().await;
    lock(0o755).expect("it is ours");
    assert!(
        matches!(refused, Err(ChoiceError::Failed(_))),
        "{refused:?}"
    );
    assert_eq!(bench.text("a.rs").as_deref(), Some("a2"));
    bench.put_back().await.expect("it works now");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
}
