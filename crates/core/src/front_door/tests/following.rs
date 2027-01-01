//! What a reader of a run sees.

use std::sync::Arc;

use serde_json::json;
use tokio::sync::{broadcast, Notify};

use super::support::{bench, message, rest, run_program, until, Turn, CHAT};
use crate::{
    front_door::{connections::Connections, RunHandle},
    protocol::{
        ConversationId, EventStore, LiveEvent, RunEvent, RunOutcome, Sequence, SystemClock, Update,
    },
    session::{LeaseStore, RunControls},
    test_support::Watch,
};

#[tokio::test]
async fn a_reader_that_comes_late_misses_nothing_saved() {
    let go_on = Arc::new(Notify::new());
    let mut turns: Vec<_> = (0..5)
        .map(|_| Turn::Call("read_file", json!({ "path": "a.txt" })))
        .collect();
    turns.push(Turn::WaitFor(go_on.clone(), "done"));
    let bench = bench(turns);
    let mut slow = bench.start("hi").await.expect("it is let in");
    let mut quick = bench.core.active_run(CHAT, Sequence(0)).await;
    let quick = quick.as_mut().expect("it can be read").as_mut();
    let quick = quick.expect("it works");
    for _ in 0..6 {
        until(quick, |event| matches!(event, RunEvent::InputBuilt(_))).await;
    }
    let other = ConversationId(uuid::Uuid::from_u128(8));
    let other = bench.core.active_run(other, Sequence(0)).await;
    assert!(other.expect("it can be read").is_none());
    let late = bench.core.active_run(CHAT, Sequence(3)).await;
    let mut late = late.expect("it can be read").expect("it works");
    go_on.notify_one();
    let (slow, late) = tokio::join!(rest(&mut slow), rest(&mut late));
    assert!(slow.len() > 20, "{}", slow.len());
    assert_eq!(slow[3..], late);
}

/// A reader that holds only two updates, while ten are saved and shown in a mixed order.
#[tokio::test]
async fn a_reader_that_falls_behind_reads_the_rest_from_the_store() {
    let (database, _) = Watch::database();
    let connections = Connections::new(CHAT, Arc::new(SystemClock), Default::default());
    let run = connections.scope.run;
    let updates = broadcast::channel(2).0;
    let controls = RunControls {
        updates: updates.clone(),
        ..connections.controls
    };
    database.take(CHAT, run).await.expect("it is free");
    let store = Arc::new(database.clone());
    let handle = RunHandle::follow(controls, store, Sequence(0)).await;
    let mut handle = handle.expect("it can be read");
    let mut saved = Vec::new();
    for _ in 0..10 {
        let event = database.append(run, &RunEvent::Resumed).await;
        saved.push(Update::Saved(event.expect("memory works")));
    }
    let show = |event: &Update| drop(updates.send(event.clone()));
    show(&saved[1]);
    show(&saved[0]);
    assert_eq!(handle.next().await.as_ref(), Some(&saved[0]));
    assert_eq!(handle.next().await.as_ref(), Some(&saved[1]));
    saved[2..].iter().for_each(show);
    let over = Some(RunOutcome::Cancelled);
    connections.outcome.send_replace(over);
    for event in &saved[2..] {
        assert_eq!(handle.next().await.as_ref(), Some(event));
    }
    assert_eq!(handle.next().await, None);
}

#[tokio::test]
async fn what_was_shown_before_the_end_still_arrives() {
    let (database, _) = Watch::database();
    let connections = Connections::new(CHAT, Arc::new(SystemClock), Default::default());
    let controls = connections.controls.clone();
    let handle = RunHandle::follow(controls, Arc::new(database), Sequence(0)).await;
    let mut handle = handle.expect("it can be read");
    for _ in 0..50 {
        connections.scope.live.send(LiveEvent::WaitOver);
    }
    let over = Some(RunOutcome::Cancelled);
    connections.outcome.send_replace(over);
    for _ in 0..50 {
        let shown = Some(Update::Live(LiveEvent::WaitOver));
        assert_eq!(handle.next().await, shown);
    }
    assert_eq!(handle.next().await, None);
}

#[tokio::test]
async fn what_a_command_prints_is_shown_while_it_runs() {
    let bench = bench(vec![run_program("echo", &["shown"]), Turn::Say("done")]);
    let mut handle = bench.start("hi").await.expect("it is let in");
    let mut shown = String::new();
    while let Some(update) = handle.next().await {
        if let Update::Live(LiveEvent::ToolOutput { text, .. }) = update {
            shown.push_str(&text);
        }
    }
    assert_eq!(shown.trim(), "shown");
}

#[tokio::test]
async fn when_the_last_event_arrives_the_next_run_can_start() {
    let turns = (0..20).map(|_| Turn::Say("done")).collect();
    let bench = bench(turns);
    for _ in 0..20 {
        let mut handle = bench.start("hi").await.expect("the chat is free");
        until(&mut handle, RunEvent::is_last).await;
    }
}

#[tokio::test]
async fn a_run_reads_messages_and_can_be_paused() {
    let go_on = Arc::new(Notify::new());
    let bench = bench(vec![
        Turn::WaitFor(go_on.clone(), "first"),
        Turn::Say("second"),
    ]);
    let mut handle = bench.start("hi").await.expect("it is let in");
    until(&mut handle, |event| {
        matches!(event, RunEvent::InputBuilt(_))
    })
    .await;
    handle.pause().await.expect("it works");
    let id = handle.send(message("and this")).await.expect("it works");
    go_on.notify_one();
    until(&mut handle, |event| *event == RunEvent::Paused).await;
    handle.resume().await.expect("it works");
    let read = until(&mut handle, |event| {
        matches!(event, RunEvent::MessageRead(_))
    });
    assert_eq!(read.await, RunEvent::MessageRead(id));
    assert!(matches!(
        handle.outcome().await,
        RunOutcome::Completed { .. }
    ));
}

#[tokio::test]
async fn a_run_that_is_over_cannot_be_steered_or_found() {
    let bench = bench(vec![Turn::Say("done")]);
    let mut handle = bench.start("hi").await.expect("it is let in");
    rest(&mut handle).await;
    assert!(handle.send(message("late")).await.is_err());
    assert!(handle.pause().await.is_err());
    handle.cancel();
    assert_eq!(handle.next().await, None);
    let found = bench.core.active_run(CHAT, Sequence(0)).await;
    assert!(found.expect("it can be read").is_none());
}
