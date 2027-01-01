//! The user looks at finished work, and talks about it meanwhile.

use super::{
    settling::{open, stopped, waits},
    support::{bench, change, request, run_program, Turn, CHAT},
};
use crate::{
    front_door::{SettleError, StartError},
    protocol::{Entry, Mode},
    test_support::{path, put},
    tools::{Decisions, Part, PartChoice},
};

/// The change of `a.txt`, with what is left of it.
fn part(rest: &str) -> Part {
    Part {
        path: path("a.txt"),
        before: Some(b"one\n".to_vec()),
        after: Some(b"two\n".to_vec()),
        rest: Some(rest.into()),
    }
}

#[tokio::test]
async fn a_question_about_finished_work_leaves_it_open() {
    let new_file = run_program("sh", &["-c", "echo new > b.txt"]);
    let bench = bench(vec![
        change(),
        Turn::Say("done"),
        Turn::Say("because"),
        new_file,
        Turn::Say("done"),
        Turn::Say("hello"),
    ]);
    bench.run(request("change it")).await;
    bench.run(request("why?")).await;
    let changes = open(&bench).await.expect("the user has not decided");
    assert!(changes.run_finished);
    assert_eq!(changes.files.len(), 1);
    assert_eq!(bench.text("a.txt").as_deref(), Some("two\n"));
    // What the user writes meanwhile is no work of the next run.
    put(bench.folder.path(), "mine.txt", "mine\n");
    bench.run(request("add a file")).await;
    let files = open(&bench).await.expect("both are open").files;
    let names: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(names, ["a.txt", "b.txt"]);

    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the files");
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));
    assert_eq!(bench.text("b.txt"), None);
    assert_eq!(bench.text("mine.txt").as_deref(), Some("mine\n"));
    bench.run(request("do it as we said")).await;
    let input = super::settling::last_input(&bench);
    assert!(input.contains("because"), "the talk is not lost: {input}");
    assert!(input.contains("undid your changes"), "{input}");
}

#[tokio::test]
async fn virtual_mode_waits_until_the_user_decided_and_the_work_stays_finished() {
    let bench = bench(vec![change(), Turn::Say("done")]);
    bench.run(request("change it")).await;
    let run = request("go on").mode(Mode::Virtual).build();
    let refused = bench.core.start(run).await.err();
    assert!(matches!(refused, Some(StartError::Unavailable(_))));
    let changes = open(&bench).await.expect("nothing was decided");
    assert!(changes.run_finished);
}

#[tokio::test]
async fn work_that_is_gone_from_the_files_is_not_open_any_more() {
    let bench = bench(vec![change(), Turn::Say("done"), Turn::Say("hello")]);
    bench.run(request("change it")).await;
    put(bench.folder.path(), "a.txt", "one\n");
    bench.run(request("I took it back")).await;
    assert_eq!(open(&bench).await, None);
}

#[tokio::test]
async fn a_part_is_undone_and_the_rest_stays_open() {
    let bench = bench(vec![change(), Turn::Say("done"), Turn::Say("hello")]);
    bench.run(request("change it")).await;
    let undone = bench.core.settle_part(CHAT, PartChoice::Undo, part("1\n"));
    undone.await.expect("the file is as the user saw it");
    assert_eq!(bench.text("a.txt").as_deref(), Some("1\n"));
    let files = open(&bench).await.expect("something is left").files;
    assert_eq!(files[0].after.as_deref(), Some(&b"1\n"[..]));
    let again = bench.core.settle_part(CHAT, PartChoice::Undo, part("1\n"));
    let again = again.await;
    assert_eq!(again, Err(SettleError::NotDecided(vec![path("a.txt")])));
    bench.run(request("and now?")).await;
    let input = super::settling::last_input(&bench);
    assert!(input.contains("undid some of them"), "{input}");
    assert!(input.contains("change it"), "{input}");
}

#[tokio::test]
async fn a_kept_part_is_not_undone_with_the_rest() {
    let bench = bench(vec![change(), Turn::Say("done")]);
    bench.run(request("change it")).await;
    let kept = bench.core.settle_part(CHAT, PartChoice::Keep, part("1\n"));
    kept.await.expect("the file is as the user saw it");
    assert_eq!(bench.text("a.txt").as_deref(), Some("two\n"));
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the file");
    assert_eq!(bench.text("a.txt").as_deref(), Some("1\n"));
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let last = chat.entries.last().map(|last| &last.entry);
    assert!(matches!(last, Some(Entry::Advice(_))), "{last:?}");
}

#[tokio::test]
async fn nothing_is_open_when_every_part_is_decided() {
    for (choice, rest, text) in [
        (PartChoice::Keep, "two\n", "two\n"),
        (PartChoice::Undo, "one\n", "one\n"),
    ] {
        let bench = bench(vec![change(), Turn::Say("done")]);
        bench.run(request("change it")).await;
        let settled = bench.core.settle_part(CHAT, choice, part(rest)).await;
        settled.expect("the file is as the user saw it");
        assert_eq!(bench.text("a.txt").as_deref(), Some(text));
        assert_eq!(open(&bench).await, None);
    }
}

#[tokio::test]
async fn unfinished_work_names_what_was_kept_before() {
    let bench = bench(vec![change(), waits(), Turn::Say("hello")]);
    stopped(&bench, 2).await;
    let kept = bench.core.settle_part(CHAT, PartChoice::Keep, part("1\n"));
    kept.await.expect("the file is as the user saw it");
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the file");
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let Some(Entry::Undone(undone)) = chat.entries.last().map(|last| &last.entry) else {
        panic!("the note is last");
    };
    assert_eq!(undone.left, [path("a.txt")]);
}
