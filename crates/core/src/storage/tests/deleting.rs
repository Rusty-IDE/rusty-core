//! Deleting chats.

use uuid::Uuid;

use super::{talk, CHAT, OTHER, RUN};
use crate::{
    context::conversation::{ChatKind, ConversationStore, Pin, StoredConversation},
    protocol::{ConversationId, EntryNumber, EventStore, RunEvent, RunId, Sequence},
    session::{ChatRemover, DeleteError, LeaseStore, LEASE_TIME},
    storage::Database,
    test_support::{new_folder, Watch},
};

const AGENT: ConversationId = ConversationId(Uuid::from_u128(5));
const ITS_AGENT: ConversationId = ConversationId(Uuid::from_u128(6));

/// A chat with a sub-agent that has a sub-agent, each with a run.
async fn family(db: &Database) -> [(ConversationId, RunId); 3] {
    talk(db, CHAT, &["one"]).await;
    let pinned = db.set_pin(CHAT, EntryNumber(1), Pin::Pinned).await;
    pinned.expect("it works");
    for (agent, parent) in [(AGENT, CHAT), (ITS_AGENT, AGENT)] {
        let begun = db.begin(agent, ChatKind::SubAgentOf(parent)).await;
        begun.expect("it works");
    }
    let runs = [(CHAT, 10), (AGENT, 11), (ITS_AGENT, 12)];
    let runs = runs.map(|(chat, run)| (chat, RunId(Uuid::from_u128(run))));
    for (chat, run) in runs {
        let lease = db.take(chat, run).await.expect("it is free");
        db.append(run, &RunEvent::Paused).await.expect("it works");
        db.release(lease).await.expect("it works");
    }
    runs
}

/// How many rows each table has.
async fn rows(db: &Database) -> Vec<i64> {
    let tables = [
        "chats",
        "entries",
        "pins",
        "runs",
        "events",
        "leases",
        "deleted_chats",
    ];
    let rows = db.transaction(move |db, _| {
        let count = |table| {
            let sql = format!("SELECT count(*) FROM {table}");
            let count = db.query_row(&sql, [], |row| row.get(0));
            count.map_err(crate::storage::database::problem)
        };
        tables.into_iter().map(count).collect()
    });
    rows.await.expect("it works")
}

#[tokio::test]
async fn a_chat_goes_with_its_sub_agents_and_nothing_else() {
    let (db, _) = Watch::database();
    let runs = family(&db).await;
    talk(&db, OTHER, &["stays"]).await;
    let other = db.load(OTHER).await;
    db.delete(CHAT).await.expect("nobody uses it");

    assert_eq!(db.load(CHAT).await, Ok(StoredConversation::default()));
    for (_, run) in runs {
        assert_eq!(db.read(run, Sequence(0)).await, Ok(vec![]));
    }
    assert_eq!(db.load(OTHER).await, other);
    assert_eq!(rows(&db).await, [1, 1, 0, 0, 0, 0, 3]);
    db.delete(CHAT).await.expect("it does nothing");
    assert_eq!(rows(&db).await, [1, 1, 0, 0, 0, 0, 3]);
}

#[tokio::test]
async fn a_chat_stays_while_it_or_a_sub_agent_works() {
    for chat in [CHAT, AGENT, ITS_AGENT] {
        let (db, watch) = Watch::database();
        family(&db).await;
        let before = rows(&db).await;
        db.take(chat, RUN).await.expect("it is free");
        assert_eq!(db.delete(CHAT).await, Err(DeleteError::InUse { by: RUN }));
        assert_eq!(rows(&db).await[..5], before[..5]);
        watch.pass(LEASE_TIME);
        db.delete(CHAT).await.expect("the run broke off");
        assert_eq!(rows(&db).await, [0, 0, 0, 0, 0, 0, 3]);
    }
}

#[tokio::test]
async fn the_disk_gets_the_space_back_and_no_text_remains() {
    let folder = new_folder();
    let file = folder.path().join("chats.db");
    let clock = Watch::database().1;
    let db = Database::open(&file, clock).expect("the folder is ours");
    let secret = "a very private word ".repeat(100_000);
    talk(&db, CHAT, &[&secret]).await;
    db.delete(CHAT).await.expect("nobody uses it");

    let mut size = 0;
    for name in ["chats.db", "chats.db-wal"] {
        let bytes = std::fs::read(folder.path().join(name)).unwrap_or_default();
        size += bytes.len();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("private word"), "{name} still has it");
    }
    assert!(size < 200_000, "{size} bytes are left");
}
