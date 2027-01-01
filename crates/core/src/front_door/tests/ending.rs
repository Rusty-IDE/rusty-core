//! How runs end, and what they leave behind.

use std::{sync::Arc, time::Instant};

use tokio::sync::Notify;
use uuid::Uuid;

use super::support::{bench, change, message, request, rest, run_program, until, Turn, CHAT};
use crate::{
    protocol::{EventStore, RunEvent, RunId, RunOutcome},
    session::LeaseStore,
    tools::Decisions,
};

#[tokio::test]
async fn a_complete_run_keeps_its_changes_and_their_originals_until_the_user_decides() {
    let program = run_program("sh", &["-c", "exit 0"]);
    let turns = vec![change(), program, Turn::Say("done"), Turn::Say("hello")];
    let bench = bench(turns);
    bench.run(request("change it")).await;
    assert_eq!(bench.text("a.txt").as_deref(), Some("two\n"));
    let kept = bench.folder.path().join(".rusty/chats/changes");
    let kept = kept.join(CHAT.0.to_string());
    let open = bench.core.open_changes(CHAT).await;
    open.expect("no run works").expect("it can be undone");
    assert!(kept.join("originals/a.txt").is_file());
    assert!(!kept.join("copy").exists(), "it would take much room");
    bench.run(request("a question")).await;
    assert!(bench.has_originals(), "nobody decided");
    let kept = bench.core.keep_changes(CHAT, &Decisions::new()).await;
    kept.expect("no run works");
    assert!(!bench.has_originals());
}

#[tokio::test]
async fn a_stopped_command_ends_the_run_and_its_changes_can_still_be_undone() {
    let bench = bench(vec![change(), run_program("sleep", &["60"])]);
    let mut handle = bench.start("hi").await.expect("it is let in");
    until(&mut handle, |event| {
        matches!(event, RunEvent::ApprovalAnswered { .. })
    })
    .await;
    let since = Instant::now();
    handle.cancel();
    let events = rest(&mut handle).await;
    assert_eq!(
        events.last(),
        Some(&RunEvent::Finished(RunOutcome::Cancelled))
    );
    assert!(since.elapsed().as_secs() < 20, "the command was stopped");
    assert!(bench.has_originals());
}

#[tokio::test]
async fn the_next_message_goes_on_with_the_changes_of_a_stopped_run() {
    let go_on = Arc::new(Notify::new());
    let turns = vec![
        change(),
        Turn::WaitFor(go_on, "never"),
        Turn::Say("now it is done"),
        Turn::Say("hello"),
    ];
    let bench = bench(turns);
    let mut handle = bench.start("hi").await.expect("it is let in");
    for _ in 0..2 {
        until(&mut handle, |event| {
            matches!(event, RunEvent::InputBuilt(_))
        })
        .await;
    }
    handle.cancel();
    assert_eq!(handle.outcome().await, RunOutcome::Cancelled);
    assert!(bench.has_originals());
    bench.run(request("go on")).await;
    assert!(bench.has_originals(), "it can be undone as a whole");
    bench.run(request("a question")).await;
    assert!(bench.has_originals(), "nobody decided");
    let kept = bench.core.keep_changes(CHAT, &Decisions::new()).await;
    kept.expect("no run works");
    assert!(!bench.has_originals());
}

#[tokio::test]
async fn a_bug_in_the_loop_fails_the_run_and_frees_the_chat() {
    let bench = bench(vec![Turn::Crash, Turn::Say("done")]);
    let events = bench.run(request("hi")).await;
    let end = events.last();
    assert!(
        matches!(end, Some(RunEvent::Finished(RunOutcome::Failed(_)))),
        "{end:?}"
    );
    bench.run(request("again")).await;
}

/// A message is read, given back or refused, and never lost.
#[tokio::test]
async fn a_message_sent_while_a_run_ends_is_never_lost() {
    for _ in 0..30 {
        let bench = bench(vec![Turn::Say("one"), Turn::Say("two")]);
        let mut handle = bench.start("hi").await.expect("it is let in");
        until(&mut handle, |event| {
            matches!(event, RunEvent::ModelReplied { .. })
        })
        .await;
        let sent = handle.send(message("and this")).await;
        let events = rest(&mut handle).await;
        let Ok(id) = sent else { continue };
        let is_known = |event: &RunEvent| {
            let returned = matches!(event, RunEvent::MessagesReturned(back) if back[0].0 == id);
            returned || *event == RunEvent::MessageRead(id)
        };
        assert!(events.iter().any(is_known), "{events:?}");
    }
}

#[tokio::test]
async fn a_run_whose_events_cannot_be_saved_keeps_its_lease_until_that_ends() {
    let go_on = Arc::new(Notify::new());
    let bench = bench(vec![Turn::WaitFor(go_on.clone(), "done")]);
    let mut handle = bench.start("hi").await.expect("it is let in");
    until(&mut handle, |event| {
        matches!(event, RunEvent::InputBuilt(_))
    })
    .await;
    // From now on the store refuses every event of this run.
    let over = RunEvent::Finished(RunOutcome::Interrupted);
    let saved = bench.database.append(handle.run(), &over).await;
    saved.expect("the run still works");
    let run = handle.run();
    go_on.notify_one();
    assert!(matches!(handle.outcome().await, RunOutcome::Failed(_)));
    let next = RunId(Uuid::from_u128(1));
    let taken = bench.database.take(CHAT, next).await;
    assert_eq!(taken, Err(crate::session::LeaseError::InUse { by: run }));
}
