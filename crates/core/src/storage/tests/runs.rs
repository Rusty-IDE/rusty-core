//! Keeping events and leases.

use uuid::Uuid;

use super::{talk, CHAT, OTHER, RUN};
use crate::{
    context::conversation::{ChatKind, ConversationStore},
    protocol::{
        CallId, Clock, Cost, EventStore, Level, ModelPick, Reason, Rejection, RunEvent, RunId,
        RunOutcome, RunSummary, Sequence, StopReason, Tokens, Usage,
    },
    session::{LeaseError, LeaseStore, LEASE_TIME, RENEW_EVERY},
    storage::Database,
    test_support::{model, pass, Watch},
};

const LATER: RunId = RunId(Uuid::from_u128(4));

fn usage() -> Usage {
    Usage {
        input: Some(Tokens(10)),
        cached: Some(Tokens(4)),
        output: None,
        thinking: None,
        cost: Some(Cost(7)),
    }
}

/// The columns of a run, as text.
async fn row(db: &Database) -> String {
    let sql =
        "SELECT concat_ws(' ', model, outcome, ended, model_calls, input_tokens, cached_tokens,
                   output_tokens, cost_millionths) FROM runs";
    let row = db.transaction(move |db, _| {
        let row = db.query_row(sql, [], |row| row.get(0));
        row.map_err(crate::storage::database::problem)
    });
    row.await.expect("there is one run")
}

#[tokio::test]
async fn events_are_numbered_and_nothing_follows_the_last() {
    let (db, _) = Watch::database();
    let replied = RunEvent::ModelReplied {
        usage: usage(),
        stop: StopReason::Finished,
    };
    assert!(db.append(RUN, &replied).await.is_err(), "it has no lease");
    db.take(CHAT, RUN).await.expect("it is free");
    let picked = RunEvent::ModelPicked(ModelPick {
        model: model(),
        level: Level::Light,
        reason: Reason::new("easy"),
        usage: usage(),
    });
    let end = RunEvent::Finished(RunOutcome::Failed(Reason::new("broken")));
    for (sequence, event) in (1..).zip([&picked, &replied, &replied, &end]) {
        let saved = db.append(RUN, event).await.expect("memory works");
        assert_eq!((saved.sequence, &saved.event), (Sequence(sequence), event));
    }
    assert!(db.append(RUN, &replied).await.is_err(), "it is over");

    let read = db.read(RUN, Sequence(2)).await.expect("it works");
    let events: Vec<_> = read
        .into_iter()
        .map(|saved| (saved.sequence.0, saved.event))
        .collect();
    assert_eq!(events, [(3, replied), (4, end)]);
    assert_eq!(db.read(LATER, Sequence(0)).await, Ok(vec![]));
    let expected = "test/large Failed 1970-01-01T00:00:00.000000Z 2 30 12 0 21";
    assert_eq!(row(&db).await, expected);
}

#[tokio::test]
async fn a_run_has_the_model_it_was_let_in_with_and_what_its_tools_asked_for() {
    let (db, _) = Watch::database();
    db.take(CHAT, RUN).await.expect("it is free");
    let let_in = RunEvent::LetIn(Box::new(pass(model())));
    let asked = RunEvent::ToolsAskedModel { usage: usage() };
    for event in [&let_in, &asked] {
        db.append(RUN, event).await.expect("it works");
    }
    assert_eq!(row(&db).await, "test/large 0 10 4 0 7");
}

#[tokio::test]
async fn a_rejection_is_the_last_event() {
    let (db, _) = Watch::database();
    db.take(CHAT, RUN).await.expect("it is free");
    let rejected = RunEvent::Rejected(Rejection { reasons: vec![] });
    db.append(RUN, &rejected).await.expect("it works");
    assert!(db.append(RUN, &RunEvent::Paused).await.is_err());
}

#[tokio::test]
async fn one_run_has_a_chat_until_its_lease_ends() {
    let (db, watch) = Watch::database();
    let lease = db.take(CHAT, RUN).await.expect("it is free");
    let used = Err(LeaseError::InUse { by: RUN });
    assert_eq!(db.take(CHAT, LATER).await, used);
    db.take(OTHER, LATER).await.expect("another chat is free");

    watch.pass(RENEW_EVERY);
    let renewed = db.renew(&lease).await.expect("it is ours");
    assert_eq!(renewed.expires, lease.expires + RENEW_EVERY);
    watch.pass(LEASE_TIME - RENEW_EVERY);
    assert_eq!(db.take(CHAT, LATER).await, used);

    // After a sleep it can still be renewed, because nobody took it.
    watch.pass(LEASE_TIME);
    assert_eq!(db.expired().await.expect("it works").len(), 2);
    let renewed = db.renew(&renewed).await.expect("nobody took it");
    watch.pass(LEASE_TIME);
    let taken = db.take(CHAT, LATER).await.expect("it expired");
    assert_eq!(db.renew(&renewed).await, Err(LeaseError::Lost));
    db.release(renewed).await.expect("it does nothing");
    assert!(db.take(CHAT, RUN).await.is_err(), "the other run has it");
    db.release(taken).await.expect("it works");
    db.take(CHAT, RUN).await.expect("it is free");
}

/// A run that used two tools and was stopped, and one of a sub-agent that still works.
async fn two_runs(db: &Database, watch: &Watch) {
    talk(db, CHAT, &["do it", "and this"]).await;
    let begun = db.begin(OTHER, ChatKind::SubAgentOf(CHAT)).await;
    begun.expect("it works");
    db.take(CHAT, RUN).await.expect("it is free");
    let used = RunEvent::ToolFinished {
        call: CallId("a".into()),
        facts: vec![],
        worked: None,
    };
    let asked = RunEvent::ToolsAskedModel { usage: usage() };
    let end = RunEvent::Finished(RunOutcome::Cancelled);
    for event in [&used, &used, &asked, &end] {
        db.append(RUN, event).await.expect("it works");
    }
    watch.pass(RENEW_EVERY);
    db.take(OTHER, LATER).await.expect("it is free");
    let saved = db.append(LATER, &RunEvent::Paused).await;
    saved.expect("it works");
}

#[tokio::test]
async fn runs_are_listed_with_their_message_and_what_they_used() {
    let (db, watch) = Watch::database();
    let started = watch.now();
    two_runs(&db, &watch).await;
    let runs = db.runs().await.expect("it works");
    let [helper, run] = runs.as_slice() else {
        panic!("{runs:?}")
    };
    assert_eq!((helper.run, helper.parent), (LATER, Some(CHAT)));
    assert_eq!((helper.ended, helper.task.as_str()), (None, ""));
    let expected = RunSummary {
        run: RUN,
        conversation: CHAT,
        parent: None,
        task: "do it".into(),
        model: None,
        started,
        ended: Some(started),
        outcome: Some("Cancelled".into()),
        model_calls: 0,
        tool_calls: 2,
        usage: Usage {
            output: Some(Tokens(0)),
            ..usage()
        },
    };
    assert_eq!(*run, expected);
}
