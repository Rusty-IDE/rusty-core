//! Keeping and undoing work that is still open.

use std::{collections::BTreeMap, sync::Arc};

use tokio::sync::Notify;
use uuid::Uuid;

use super::support::{
    bench, builder, change, integration, named, request, run_program, until, Bench, Turn, CHAT,
};
use crate::{
    front_door::{SettleError, StartError},
    protocol::{ConversationId, Entry, Mode, ModelChoice, RunEvent},
    test_support::{path, put},
    tools::{ChangedBy, ChangedFile, Changes, Decision, Decisions, Place, Since},
};

/// Works until the model was asked this often, and is stopped then.
async fn stopped(bench: &Bench, asked: usize) {
    let mut handle = bench.start("change it").await.expect("it is let in");
    for _ in 0..asked {
        until(&mut handle, |event| {
            matches!(event, RunEvent::InputBuilt(_))
        })
        .await;
    }
    handle.cancel();
    handle.outcome().await;
}

fn waits() -> Turn {
    Turn::WaitFor(Arc::new(Notify::new()), "never")
}

async fn open(bench: &Bench) -> Option<Changes> {
    let open = bench.core.open_changes(CHAT).await;
    open.expect("no run works")
}

/// The change of `a.txt` that the scripts make.
fn changed(place: Place, since: Since) -> Changes {
    let file = ChangedFile {
        path: path("a.txt"),
        by: ChangedBy::Tool,
        since,
        before: Some(b"one\n".to_vec()),
        after: Some(b"two\n".to_vec()),
    };
    Changes {
        files: vec![file],
        place,
        may_be_more: false,
        run_finished: false,
    }
}

fn decide(decision: Decision) -> Decisions {
    BTreeMap::from([(path("a.txt"), decision)])
}

/// What the model was told in its latest input.
fn last_input(bench: &Bench) -> String {
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    format!("{:?}", inputs.last().expect("it was asked").history)
}

#[tokio::test]
async fn an_undone_run_leaves_no_change_and_only_a_note_for_the_model() {
    let new_file = run_program("sh", &["-c", "echo new > b.txt"]);
    let bench = bench(vec![change(), new_file, waits(), Turn::Say("hello")]);
    stopped(&bench, 3).await;
    let files = open(&bench).await.expect("the run did not finish").files;
    let names: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(names, ["a.txt", "b.txt"]);
    assert_eq!(files[1].by, ChangedBy::Command);

    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the files");
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));
    assert_eq!(bench.text("b.txt"), None);
    assert_eq!(open(&bench).await, None);
    let again = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    assert_eq!(again, Err(SettleError::NothingOpen));

    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    assert!(matches!(chat.entries[0].entry, Entry::User(_)));
    bench.run(request("something else")).await;
    let input = last_input(&bench);
    assert!(!input.contains("change it"), "{input}");
    assert!(input.contains("the user stopped it"), "{input}");
    assert!(input.contains("echo new > b.txt"), "{input}");
}

#[tokio::test]
async fn finished_work_can_be_undone_until_the_next_message() {
    let new_file = || run_program("sh", &["-c", "echo new > b.txt"]);
    let bench = bench(vec![
        change(),
        new_file(),
        Turn::Say("done"),
        Turn::Say("hello"),
        run_program("sh", &["-c", "echo three > a.txt"]),
        Turn::Say("done"),
        Turn::Say("nothing"),
    ]);
    bench.run(request("change it")).await;
    let changes = open(&bench).await.expect("it can be undone");
    assert!(changes.run_finished);
    assert_eq!(changes.files.len(), 2);
    // The user goes on by hand. That is not the work of the run.
    put(bench.folder.path(), "mine.txt", "mine\n");
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed these files");
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));
    assert_eq!(bench.text("b.txt"), None);
    assert_eq!(bench.text("mine.txt").as_deref(), Some("mine\n"));
    bench.run(request("a question")).await;
    let input = last_input(&bench);
    assert!(!input.contains("change it"), "{input}");
    assert!(input.contains("the work was finished"), "{input}");
    assert_eq!(open(&bench).await, None, "nothing was changed");

    bench.run(request("change it again")).await;
    bench.run(request("a question")).await;
    assert_eq!(open(&bench).await, None, "the next message keeps it");
    assert_eq!(bench.text("a.txt").as_deref(), Some("three\n"));
}

#[tokio::test]
async fn finished_work_asks_before_it_undoes_what_the_user_changed_since() {
    let bench = bench(vec![change(), Turn::Say("done")]);
    bench.run(request("change it")).await;
    put(bench.folder.path(), "a.txt", "mine\n");
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    assert_eq!(undone, Err(SettleError::NotDecided(vec![path("a.txt")])));
    assert_eq!(bench.text("a.txt").as_deref(), Some("mine\n"));
}

#[tokio::test]
async fn undoing_covers_every_run_since_the_first_that_did_not_finish() {
    let bench = bench(vec![Turn::Say("before"), change(), waits(), waits()]);
    bench.run(request("a question")).await;
    stopped(&bench, 2).await;
    stopped(&bench, 1).await;
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("nobody else changed the file");
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let Some(Entry::Undone(undone)) = chat.entries.last().map(|last| &last.entry) else {
        panic!("the note is last");
    };
    // After the question and its answer.
    assert_eq!(undone.first.0, 3);
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));
}

#[tokio::test]
async fn the_user_decides_about_a_file_that_changed_since() {
    for (decision, text, is_told) in [
        (Decision::Overwrite, "one\n", false),
        (Decision::Leave, "mine\n", true),
    ] {
        let bench = bench(vec![change(), waits(), Turn::Say("hello")]);
        stopped(&bench, 2).await;
        put(bench.folder.path(), "a.txt", "mine\n");
        let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
        assert_eq!(undone, Err(SettleError::NotDecided(vec![path("a.txt")])));
        assert!(open(&bench).await.is_some());
        let undone = bench.core.undo_changes(CHAT, &decide(decision)).await;
        undone.expect("it is decided");
        assert_eq!(bench.text("a.txt").as_deref(), Some(text));
        bench.run(request("go on")).await;
        let input = last_input(&bench);
        assert_eq!(input.contains("which the user kept"), is_told, "{input}");
    }
}

#[tokio::test]
async fn kept_changes_stay_and_cannot_be_undone() {
    let bench = bench(vec![change(), waits()]);
    stopped(&bench, 2).await;
    let expected = changed(Place::InTheProject, Since::Nothing);
    assert_eq!(open(&bench).await, Some(expected));
    let kept = bench.core.keep_changes(CHAT, &Decisions::new()).await;
    kept.expect("no run works");
    assert_eq!(bench.text("a.txt").as_deref(), Some("two\n"));
    for again in [
        bench.core.keep_changes(CHAT, &Decisions::new()).await,
        bench.core.undo_changes(CHAT, &Decisions::new()).await,
    ] {
        assert_eq!(again, Err(SettleError::NothingOpen));
    }
}

#[tokio::test]
async fn virtual_changes_wait_until_they_are_kept_also_when_the_app_was_closed() {
    let read = Turn::Call("read_file", serde_json::json!({ "path": "a.txt" }));
    let bench = bench(vec![change(), Turn::Say("done"), read, Turn::Say("done")]);
    bench.run(request("change it").mode(Mode::Virtual)).await;
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));

    let core = builder(&bench.folder, &bench.database, bench.user.clone())
        .integration(integration(&bench.script))
        .build()
        .expect("the parts fit");
    let later = request("read it").mode(Mode::Virtual).build();
    let handle = core.start(later).await.expect("it goes on");
    handle.outcome().await;
    assert!(last_input(&bench).contains("two"));

    let expected = changed(Place::OnlyInTheChat, Since::Nothing);
    assert_eq!(open(&bench).await, Some(expected));
    let kept = core.keep_changes(CHAT, &Decisions::new()).await;
    kept.expect("nobody else changed the file");
    assert_eq!(bench.text("a.txt").as_deref(), Some("two\n"));
    assert_eq!(open(&bench).await, None);
}

#[tokio::test]
async fn the_model_is_told_the_mode() {
    let bench = bench(vec![Turn::Say("done"), Turn::Say("done")]);
    bench.run(request("hi")).await;
    bench.run(request("hi").mode(Mode::Plan)).await;
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let told = |at: usize| format!("{:?}", inputs[at].instructions).contains("plan mode");
    assert_eq!((told(0), told(1)), (false, true));
}

#[tokio::test]
async fn undone_virtual_changes_are_gone_for_the_model_too() {
    let bench = bench(vec![change(), Turn::Say("done"), Turn::Say("hello")]);
    bench.run(request("change it").mode(Mode::Virtual)).await;
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("no run works");
    assert_eq!(open(&bench).await, None);
    bench.run(request("something else")).await;
    let input = last_input(&bench);
    assert!(!input.contains("change it"), "{input}");
    assert!(input.contains("the work was finished"), "{input}");
}

#[tokio::test]
async fn a_virtual_change_never_replaces_work_of_the_user_without_asking() {
    for (decision, text, is_told) in [
        (Decision::Overwrite, "two\n", false),
        (Decision::Leave, "mine\n", true),
    ] {
        let bench = bench(vec![change(), Turn::Say("done"), Turn::Say("hello")]);
        bench.run(request("change it").mode(Mode::Virtual)).await;
        put(bench.folder.path(), "a.txt", "mine\n");
        let kept = bench.core.keep_changes(CHAT, &Decisions::new()).await;
        assert_eq!(kept, Err(SettleError::NotDecided(vec![path("a.txt")])));
        let kept = bench.core.keep_changes(CHAT, &decide(decision)).await;
        kept.expect("it is decided");
        assert_eq!(bench.text("a.txt").as_deref(), Some(text));
        bench.run(request("go on")).await;
        let input = last_input(&bench);
        assert_eq!(input.contains("but not those of these files"), is_told);
    }
}

#[tokio::test]
async fn real_and_virtual_changes_are_never_open_together() {
    let bench = bench(vec![waits(), change(), waits()]);
    let refused = |problem: Option<StartError>, text: &str| match problem {
        Some(StartError::Unavailable(why)) => assert!(why.0.contains(text), "{why:?}"),
        other => panic!("it does not start: {other:?}"),
    };
    // A stopped run that changed nothing is not in the way.
    stopped(&bench, 1).await;
    let run = request("change it").mode(Mode::Virtual).build();
    let mut handle = bench.core.start(run).await.expect("nothing was changed");
    for _ in 0..2 {
        until(&mut handle, |event| {
            matches!(event, RunEvent::InputBuilt(_))
        })
        .await;
    }
    handle.cancel();
    handle.outcome().await;
    for mode in [Mode::Execute, Mode::Plan] {
        let run = bench.core.start(request("go on").mode(mode).build()).await;
        refused(run.err(), "virtual mode wait for you");
    }

    let bench = super::support::bench(vec![change(), waits()]);
    stopped(&bench, 2).await;
    let run = request("go on").mode(Mode::Virtual).build();
    refused(bench.core.start(run).await.err(), "unfinished run");
}

#[tokio::test]
async fn nothing_is_decided_while_a_run_works() {
    let bench = bench(vec![change(), waits(), waits()]);
    stopped(&bench, 2).await;
    let mut recipe = request("another chat").build();
    recipe.conversation = ConversationId(Uuid::from_u128(8));
    let other = bench.core.start(recipe.clone()).await.expect("it is free");
    let (chat, other_chat, none) = (CHAT, recipe.conversation, Decisions::new());
    let in_use = SettleError::InUse { by: other.run() };
    let looked = bench.core.open_changes(other_chat).await;
    assert_eq!(looked, Err(in_use.clone()));
    let kept = bench.core.keep_changes(other_chat, &none).await;
    assert_eq!(kept, Err(in_use.clone()));
    // That run could take the files for changes of its own.
    assert_eq!(bench.core.undo_changes(chat, &none).await, Err(in_use));
    let kept = bench.core.keep_changes(chat, &none).await;
    kept.expect("this chat is free");
    other.cancel();
    other.outcome().await;
}

#[tokio::test]
async fn a_run_that_failed_before_it_began_can_be_undone_without_a_note() {
    let bench = bench(vec![Turn::Say("hello")]);
    bench.run(request("a question")).await;
    let mut recipe = request("hi").build();
    recipe.models = ModelChoice::One(named("test", "broken"));
    assert!(bench.core.start(recipe).await.is_err());
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("no run works");
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    assert_eq!(chat.entries.len(), 2, "the question and its answer");
}
