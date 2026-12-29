//! What happens to runs whose app stopped.

use crate::{
    protocol::{ConversationId, EventStore, RunEvent, RunId, RunOutcome, Sequence},
    session::{close_broken_runs, LeaseError, LeaseStore, LEASE_TIME},
    storage::Database,
    test_support::Watch,
};
use uuid::Uuid;

const CHAT: ConversationId = ConversationId(Uuid::from_u128(1));
const RUN: RunId = RunId(Uuid::from_u128(2));

async fn close(db: &Database) -> Vec<RunId> {
    close_broken_runs(db, db).await.expect("memory works")
}

async fn events(db: &Database) -> Vec<RunEvent> {
    let saved = db.read(RUN, Sequence(0)).await.expect("memory works");
    saved.into_iter().map(|saved| saved.event).collect()
}

#[tokio::test]
async fn a_broken_run_gets_an_ending_and_the_chat_is_free() {
    let (db, watch) = Watch::database();
    let lease = db.take(CHAT, RUN).await.expect("it is free");
    db.append(RUN, &RunEvent::Paused).await.expect("it works");
    assert!(close(&db).await.is_empty(), "it still works");

    watch.pass(LEASE_TIME);
    assert_eq!(close(&db).await, [RUN]);
    let end = RunEvent::Finished(RunOutcome::Interrupted);
    assert_eq!(events(&db).await, [RunEvent::Paused, end]);
    assert!(close(&db).await.is_empty(), "only once");

    // The run only slept. It can neither go on nor save.
    assert_eq!(db.renew(&lease).await, Err(LeaseError::Lost));
    assert!(db.append(RUN, &RunEvent::Resumed).await.is_err());
    db.take(CHAT, RunId(Uuid::from_u128(3)))
        .await
        .expect("it is free again");
}

#[tokio::test]
async fn a_run_that_ended_or_never_began_only_loses_its_lease() {
    for saved in [vec![RunEvent::Finished(RunOutcome::Cancelled)], vec![]] {
        let (db, watch) = Watch::database();
        db.take(CHAT, RUN).await.expect("it is free");
        for event in &saved {
            db.append(RUN, event).await.expect("it works");
        }
        watch.pass(LEASE_TIME);
        assert!(close(&db).await.is_empty());
        assert_eq!(events(&db).await, saved);
        assert!(db.expired().await.expect("memory works").is_empty());
    }
}
