//! What commands change can be put back.

use std::{fs, sync::Arc};

use tokio::sync::{mpsc, oneshot, watch};

use super::support::{bench, create, delete, replace, Bench};
use crate::{
    test_support::{command, path, put, run_scope},
    tools::{
        ChangedBy::{Command, Tool},
        Commands, Line, LocalCommands, RecordingCommands, Since, Talk,
    },
};

/// Runs a command that writes these files, and deletes those without a text.
async fn writes(bench: &Bench, files: &'static [(&str, Option<&str>)]) {
    let folder = bench.folder.path().to_path_buf();
    let work = move || {
        for (name, text) in files {
            match text {
                Some(text) => put(&folder, name, text),
                None => fs::remove_file(folder.join(name)).expect("it is there"),
            }
        }
    };
    bench.command(work).await;
}

fn by_command(name: &str) -> (String, crate::tools::ChangedBy, Since) {
    (name.into(), Command, Since::Nothing)
}

#[tokio::test]
async fn everything_is_as_before() {
    let bench = bench(&[("a.rs", "a"), ("gone.rs", "gone"), ("same.rs", "same")]);
    let changes = &[
        ("a.rs", Some("aa")),
        ("new/b.rs", Some("b")),
        ("gone.rs", None),
        ("same.rs", Some("same")),
    ];
    writes(&bench, changes).await;
    let changed = [
        by_command("a.rs"),
        by_command("gone.rs"),
        by_command("new/b.rs"),
    ];
    assert_eq!(bench.changed().await, changed);
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("gone.rs").as_deref(), Some("gone"));
    assert_eq!(bench.text("new/b.rs"), None);
    assert_eq!(bench.text("same.rs").as_deref(), Some("same"));
}

#[tokio::test]
async fn files_that_are_not_text_come_back() {
    let bench = bench(&[]);
    let picture = [0_u8, 159, 146, 150];
    put(bench.folder.path(), "a.png", picture);
    writes(&bench, &[("a.png", Some("broken"))]).await;
    bench.put_back().await.expect("nobody else changed it");
    let now = fs::read(bench.folder.path().join("a.png"));
    assert_eq!(now.expect("it is back"), picture);
}

#[tokio::test]
async fn tools_and_commands_share_one_original() {
    let bench = bench(&[("a.rs", "a"), ("b.rs", "b")]);
    bench
        .tool(&[replace("a.rs", "a", "tool"), create("c.rs", "c")])
        .await;
    writes(
        &bench,
        &[("a.rs", Some("formatted")), ("b.rs", Some("formatted"))],
    )
    .await;
    bench
        .tool(&[
            replace("b.rs", "formatted", "tool"),
            replace("a.rs", "formatted", "again"),
        ])
        .await;
    let c = ("c.rs".into(), Tool, Since::Nothing);
    assert_eq!(
        bench.changed().await,
        [by_command("a.rs"), by_command("b.rs"), c]
    );
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("b.rs").as_deref(), Some("b"));
}

#[tokio::test]
async fn what_the_user_saved_between_commands_is_the_original() {
    let bench = bench(&[("a.rs", "a"), ("b.rs", "b")]);
    writes(&bench, &[("b.rs", Some("bb"))]).await;
    put(bench.folder.path(), "a.rs", "by the user");
    put(bench.folder.path(), "mine.rs", "by the user");
    writes(&bench, &[("a.rs", Some("aa")), ("mine.rs", Some("bad"))]).await;
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text("a.rs").as_deref(), Some("by the user"));
    assert_eq!(bench.text("mine.rs").as_deref(), Some("by the user"));
}

#[tokio::test]
async fn a_change_of_the_user_between_two_of_the_attempt_is_noticed() {
    let bench = bench(&[("a.rs", "a")]);
    writes(&bench, &[("a.rs", Some("aa"))]).await;
    put(bench.folder.path(), "a.rs", "by the user");
    writes(&bench, &[("a.rs", Some("formatted"))]).await;
    let changed = ("a.rs".into(), Command, Since::ChangedByOthers);
    assert_eq!(bench.changed().await, [changed]);
}

#[tokio::test]
async fn a_file_git_ignored_until_now_is_not_deleted() {
    let files = [
        (".git/HEAD", ""),
        (".gitignore", "data.db\n"),
        ("data.db", "precious"),
    ];
    let bench = bench(&files);
    writes(&bench, &[(".gitignore", Some("")), ("new.rs", Some("x"))]).await;
    assert_eq!(
        bench.changed().await,
        [by_command(".gitignore"), by_command("new.rs")]
    );
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text("data.db").as_deref(), Some("precious"));
    assert_eq!(bench.text("new.rs"), None);
}

#[tokio::test]
async fn a_file_git_ignores_from_now_on_comes_back() {
    let bench = bench(&[(".git/HEAD", ""), (".gitignore", ""), ("a.rs", "a")]);
    writes(
        &bench,
        &[(".gitignore", Some("a.rs\n")), ("a.rs", Some("aa"))],
    )
    .await;
    bench.put_back().await.expect("nobody else changed them");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
}

#[tokio::test]
async fn commands_that_overlap_are_both_seen() {
    let bench = bench(&[("a.rs", "a"), ("b.rs", "b")]);
    let folder = bench.folder.path();
    let server = bench.attempt.command_starts().await;
    put(folder, "a.rs", "by the server");
    writes(&bench, &[("b.rs", Some("bb"))]).await;
    // A tool can work while the server runs, and says so itself.
    bench.tool(&[create("c.rs", "c")]).await;
    put(folder, "d.rs", "by the server");
    drop(server);
    let c = ("c.rs".into(), Tool, Since::Nothing);
    let changed = [
        by_command("a.rs"),
        by_command("b.rs"),
        c,
        by_command("d.rs"),
    ];
    assert_eq!(bench.changed().await, changed);
    // Afterwards changes are the user's again.
    put(folder, "e.rs", "by the user");
    put(folder, "b.rs", "by the user");
    let changed = bench.changed().await;
    assert_eq!(changed.len(), 4);
    assert_eq!(changed[1].2, Since::ChangedByOthers);
}

#[tokio::test]
async fn a_real_command_that_moves_a_file_is_undone() {
    let bench = bench(&[("a.rs", "a")]);
    let real = Arc::new(LocalCommands::new(bench.folder.path().into(), None));
    let commands = RecordingCommands::new(real, bench.attempt.clone());
    let result = commands
        .run(command("mv", &["a.rs", "b.rs"]), &run_scope())
        .await;
    result.expect("it works");
    assert_eq!(
        bench.changed().await,
        [by_command("a.rs"), by_command("b.rs")]
    );
    let put_back = bench.put_back().await.expect("nobody else changed them");
    assert_eq!(put_back.done, [path("a.rs"), path("b.rs")]);
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
    assert_eq!(bench.text("b.rs"), None);
}

#[tokio::test]
async fn what_a_program_that_stays_open_changes_is_undone() {
    let bench = bench(&[("a.rs", "a")]);
    let real = Arc::new(LocalCommands::new(bench.folder.path().into(), None));
    let commands = RecordingCommands::new(real, bench.attempt.clone());
    let (lines, to_type) = mpsc::channel(1);
    let (typed, was_typed) = oneshot::channel();
    let line = Line {
        text: "echo b > a.rs".into(),
        scope: run_scope(),
        typed,
    };
    lines.send(line).await.expect("there is room");
    // Without more lines the shell ends.
    drop(lines);
    let talk = Talk {
        lines: to_type,
        printed: watch::Sender::default(),
    };
    let result = commands.talk(command("sh", &[]), talk, &run_scope()).await;
    result.expect("it works");
    assert_eq!(was_typed.await, Ok(Ok(())));
    // Afterwards changes are the user's again.
    put(bench.folder.path(), "c.rs", "by the user");
    assert_eq!(bench.changed().await, [by_command("a.rs")]);
    bench.put_back().await.expect("nobody else changed it");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
}

#[tokio::test]
async fn a_deleted_file_that_the_tool_knew_is_seen() {
    let bench = bench(&[("a.rs", "a")]);
    bench.tool(&[delete("a.rs", "a")]).await;
    writes(&bench, &[("a.rs", Some("generated"))]).await;
    assert_eq!(bench.changed().await, [by_command("a.rs")]);
    bench.put_back().await.expect("nobody else changed it");
    assert_eq!(bench.text("a.rs").as_deref(), Some("a"));
}

#[tokio::test]
async fn a_file_a_command_wrote_without_changing_it_is_left_alone() {
    let bench = bench(&[("a.rs", "a")]);
    writes(&bench, &[("a.rs", Some("a"))]).await;
    put(bench.folder.path(), "a.rs", "by the user");
    assert_eq!(bench.changed().await, []);
}

#[tokio::test]
async fn a_file_the_user_deleted_between_commands_stays_deleted() {
    let bench = bench(&[("a.rs", "a")]);
    writes(&bench, &[]).await;
    fs::remove_file(bench.folder.path().join("a.rs")).expect("it is there");
    writes(&bench, &[]).await;
    writes(&bench, &[]).await;
    assert_eq!(bench.changed().await, []);
}
