//! An attempt survives when the app stops in the middle, and says when it may not know everything.

use std::{fs, io::Write};

use super::support::{bench, create, replace, Bench};
use crate::{
    test_support::put,
    tools::ChangedBy::{Command, Tool},
    tools::Since,
};

fn add_to_log(bench: &Bench, text: &str) {
    let log = bench.folder.path().join(".rusty/undo/chat/log");
    let mut log = fs::File::options()
        .append(true)
        .open(log)
        .expect("there is a log");
    log.write_all(text.as_bytes()).expect("the file is ours");
}

async fn may_be_more(bench: &Bench) -> bool {
    let changes = bench.attempt.changes().await;
    changes.expect("the files can be read").may_be_more
}

#[tokio::test]
async fn an_attempt_goes_on_after_a_crash() {
    let mut bench = bench(&[("a.rs", "a")]);
    bench
        .tool(&[replace("a.rs", "a", "a2"), create("b.rs", "b")])
        .await;
    bench.reopen();
    bench.tool(&[replace("a.rs", "a2", "a3")]).await;
    bench.reopen();
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("b.rs"), None);
}

#[tokio::test]
async fn a_change_that_was_announced_and_not_made_is_none() {
    let mut bench = bench(&[("a.rs", "a")]);
    let changes = [replace("a.rs", "a", "a2"), create("b.rs", "b")];
    bench
        .attempt
        .before_change(&changes)
        .expect("the originals can be kept");
    bench.reopen();
    assert_eq!(bench.changed().await, []);
}

#[tokio::test]
async fn a_command_that_ran_during_the_crash_is_seen() {
    let mut bench = bench(&[("a.rs", "a")]);
    let running = bench.attempt.command_starts().await;
    std::mem::forget(running);
    put(bench.folder.path(), "a.rs", "half do");
    bench.reopen();
    assert_eq!(
        bench.changed().await,
        [("a.rs".into(), Command, Since::Nothing)]
    );
    // From then on nothing runs any more.
    put(bench.folder.path(), "b.rs", "by the user");
    assert_eq!(bench.changed().await.len(), 1);
}

#[tokio::test]
async fn a_half_written_line_is_left_out() {
    let mut bench = bench(&[("a.rs", "a")]);
    bench.tool(&[replace("a.rs", "a", "a2")]).await;
    add_to_log(&bench, "{\"File\":[\"b.r");
    for _ in 0..2 {
        bench.reopen();
        bench.tool(&[create("c.rs", "c")]).await;
        assert_eq!(bench.changed().await.len(), 2);
        assert!(!may_be_more(&bench).await);
        fs::remove_file(bench.folder.path().join("c.rs")).expect("it is there");
    }
}

#[tokio::test]
async fn a_line_that_cannot_be_read_is_reported() {
    let mut bench = bench(&[("a.rs", "a")]);
    bench.tool(&[replace("a.rs", "a", "a2")]).await;
    add_to_log(&bench, "something else\n");
    bench.reopen();
    assert!(may_be_more(&bench).await);
    assert_eq!(
        bench.changed().await,
        [("a.rs".into(), Tool, Since::Nothing)]
    );
}

#[tokio::test]
async fn a_workspace_that_is_too_large_is_reported() {
    let mut bench = bench(&[("a.rs", "a")]);
    let large =
        fs::File::create(bench.folder.path().join("large.bin")).expect("the folder is ours");
    // It takes no room on the disk.
    large
        .set_len(2 * 1024 * 1024 * 1024)
        .expect("the file is ours");
    bench.command(|| ()).await;
    bench.tool(&[replace("a.rs", "a", "a2")]).await;
    bench.reopen();
    assert!(may_be_more(&bench).await);
    bench
        .put_back()
        .await
        .expect("what tools changed is still known");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_cannot_be_read_does_not_hide_the_others() {
    use std::os::unix::fs::PermissionsExt;
    let bench = bench(&[("a.rs", "a"), ("locked", "x")]);
    let locked = bench.folder.path().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("it is ours");
    let folder = bench.folder.path().to_path_buf();
    bench.command(move || put(&folder, "a.rs", "aa")).await;
    assert_eq!(
        bench.changed().await,
        [("a.rs".into(), Command, Since::Nothing)]
    );
    assert!(may_be_more(&bench).await);
}

#[tokio::test]
async fn a_change_is_refused_when_its_original_cannot_be_kept() {
    use crate::{test_support::run_scope, tools::Files};
    let bench = bench(&[("a.rs", "a")]);
    let originals = bench.folder.path().join(".rusty/undo/chat/originals");
    fs::write(originals, "in the way").expect("the folder is ours");
    let changes = [replace("a.rs", "a", "a2")];
    let refused = bench.files().change(&changes, &run_scope()).await;
    let refused = refused.expect_err("there is no room for the original");
    assert!(
        refused
            .to_string()
            .contains("its original could not be kept"),
        "{refused}"
    );
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_could_not_be_copied_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let bench = bench(&[("locked", "x")]);
    let locked = bench.folder.path().join("locked");
    let lock = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode));
    lock(0o000).expect("it is ours");
    let running = bench.attempt.command_starts().await;
    lock(0o644).expect("it is ours");
    put(bench.folder.path(), "locked", "changed");
    drop(running);
    assert!(may_be_more(&bench).await);
}

#[cfg(unix)]
#[test]
fn a_copy_keeps_its_date_and_replaces_an_unfinished_one() {
    use super::super::kept_files::{stamp, KeptFiles};
    use crate::test_support::{new_folder, path};
    use std::os::unix::fs::PermissionsExt;
    let folder = new_folder();
    put(folder.path(), "a.rs", "a");
    put(folder.path(), "kept/unfinished", "half");
    let unfinished = folder.path().join("kept/unfinished");
    fs::set_permissions(unfinished, fs::Permissions::from_mode(0o444)).expect("it is ours");
    let file = folder.path().join("a.rs");
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let open = fs::File::options()
        .write(true)
        .open(&file)
        .expect("it is there");
    open.set_modified(old).expect("it is ours");
    let kept = KeptFiles::new(&folder.path().join("kept")).expect("the folder is ours");
    let copy = kept.copy(&path("a.rs"));
    kept.keep(&file, &copy).expect("there is room");
    assert_eq!(stamp(&copy), stamp(&file));
    assert!(stamp(&copy).is_some());
}

#[tokio::test]
async fn an_attempt_is_untouched_until_a_tool_or_a_command_works() {
    let mut bench = bench(&[("a.rs", "a")]);
    assert!(bench.attempt.is_untouched());
    // The app stopped during a command, so nobody knows what it did.
    let log = bench.folder.path().join(".rusty/undo/chat/log");
    fs::write(log, "{\"CommandRan\":true}\n").expect("the folder is ours");
    bench.reopen();
    assert!(!bench.attempt.is_untouched());
}
