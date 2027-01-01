//! Work that waits for the user while runs go on, and deciding about parts of it.

use std::fs;

use super::support::{bench, replace, Bench};
use crate::{
    test_support::path,
    tools::{ChangedBy, Part, PartChoice, Since},
};

fn part(before: &str, after: &str, rest: &str) -> Part {
    Part {
        path: path("a"),
        before: Some(before.into()),
        after: Some(after.into()),
        rest: Some(rest.into()),
    }
}

/// The work is finished, and the next run begins after the app was closed.
fn next_run(bench: &mut Bench) {
    bench.attempt.finish().expect("it can be written");
    bench.reopen();
    bench.attempt.go_on().expect("there is room");
    bench.reopen();
    assert!(!bench.attempt.is_finished());
}

#[tokio::test]
async fn what_the_user_wrote_between_two_runs_is_not_taken_for_their_work() {
    let mut bench = bench(&[("a", "1"), ("b", "1")]);
    let folder = bench.folder.path().to_owned();
    let write = move |name: &str, text: &str| {
        fs::write(folder.join(name), text).expect("the folder is ours");
    };
    bench.tool(&[replace("a", "1", "2")]).await;
    let by_command = write.clone();
    bench.command(move || by_command("new", "1")).await;
    bench.attempt.finish().expect("it can be written");
    write("b", "mine");
    write("mine", "mine");
    next_run(&mut bench);
    bench.command(move || write("later", "3")).await;
    let changed = bench.changed().await;
    let of_command = |name: &str| (name.to_owned(), ChangedBy::Command, Since::Nothing);
    let of_tool = ("a".to_owned(), ChangedBy::Tool, Since::Nothing);
    assert_eq!(changed, [of_tool, of_command("later"), of_command("new")]);

    let base = bench.attempt.base().expect("another run went before");
    let since = bench.attempt.changed_since(base).await;
    let since = since.expect("it can be read").expect("it is there");
    let since: Vec<_> = since.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(since, ["later"]);
    bench.put_back().await.expect("nobody else changed these");
    let now = ["a", "b", "mine", "new", "later"].map(|name| bench.text(name));
    let text = |text: &str| Some(text.to_owned());
    assert_eq!(now, [text("1"), text("mine"), text("mine"), None, None]);
}

#[tokio::test]
async fn what_is_left_of_a_file_can_be_undone_after_parts_were_decided() {
    let mut bench = bench(&[("a", "1 2 3")]);
    bench.tool(&[replace("a", "1 2 3", "x y z")]).await;
    let keep = part("1 2 3", "x y z", "x 2 3");
    let kept = bench.attempt.settle_part(PartChoice::Keep, keep).await;
    kept.expect("it is as it was shown");
    let undo = part("x 2 3", "x y z", "x 2 z");
    let undone = bench.attempt.settle_part(PartChoice::Undo, undo).await;
    undone.expect("it is as it was shown");
    next_run(&mut bench);
    bench.tool(&[replace("a", "x 2 z", "x 2 w")]).await;
    let changed = bench.changed().await;
    assert_eq!(changed, [("a".into(), ChangedBy::Tool, Since::Nothing)]);
    bench.put_back().await.expect("nobody else changed it");
    assert_eq!(bench.text("a").as_deref(), Some("x 2 3"));
}

#[tokio::test]
async fn an_undone_part_says_still_that_somebody_else_changed_the_file() {
    let bench = bench(&[("a", "1 2")]);
    bench.tool(&[replace("a", "1 2", "x y")]).await;
    fs::write(bench.folder.path().join("a"), "x y mine").expect("the folder is ours");
    let undo = part("1 2", "x y mine", "1 y mine");
    let undone = bench.attempt.settle_part(PartChoice::Undo, undo).await;
    undone.expect("the user saw the line");
    assert_eq!(bench.text("a").as_deref(), Some("1 y mine"));
    assert_eq!(bench.changed().await[0].2, Since::ChangedByOthers);
}

#[cfg(unix)]
#[tokio::test]
async fn a_program_stays_one_when_a_part_is_undone() {
    use std::os::unix::fs::PermissionsExt;
    let bench = bench(&[("a", "1 2")]);
    let file = bench.folder.path().join("a");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("the folder is ours");
    bench.tool(&[replace("a", "1 2", "x y")]).await;
    let undo = part("1 2", "x y", "1 y");
    let undone = bench.attempt.settle_part(PartChoice::Undo, undo).await;
    undone.expect("it is as it was shown");
    let mode = fs::metadata(&file).expect("it is there").permissions();
    assert_eq!(mode.mode() & 0o777, 0o755);
}
