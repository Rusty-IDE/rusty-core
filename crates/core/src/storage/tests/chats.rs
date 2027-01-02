//! Saving and loading chats.

use std::time::Duration;

use serde_json::json;
use uuid::Uuid;

use super::{number, talk, user, CHAT, OTHER, RUN};
use crate::{
    context::{
        compaction::{Compaction, Summary},
        conversation::{
            AppSettings, ChatKind, ChatPin, ConversationStore, OldChat, OldEntry, Pin,
            StoredConversation,
        },
    },
    protocol::{
        ConversationId, Entry, EntryNumber, MessagePart, StoreError, Timestamp, UserMessage,
    },
    test_support::Watch,
};

#[tokio::test]
async fn a_chat_is_loaded_as_it_was_saved() {
    let (db, watch) = Watch::database();
    let mut saved = talk(&db, CHAT, &["one", "two"]).await;
    watch.pass(Duration::from_micros(1_500));
    let more = db.add(CHAT, number(2), RUN, vec![user("three")]).await;
    saved.extend(more.expect("nothing was missed"));
    let compaction = Compaction {
        at: EntryNumber(2),
        summary: Some(Summary {
            up_to: EntryNumber(1),
            text: "short".into(),
        }),
        longest_output: None,
    };
    let compacted = db.compact(CHAT, compaction.clone()).await;
    compacted.expect("it works");
    let settings = AppSettings(json!({ "mode": "auto" }));
    let set = db.set_app_settings(CHAT, settings.clone()).await;
    set.expect("it works");
    for (entry, pin) in [
        (3, Pin::Pinned),
        (1, Pin::Pinned),
        (1, Pin::Pinned),
        (3, Pin::NotPinned),
    ] {
        let pinned = db.set_pin(CHAT, EntryNumber(entry), pin).await;
        pinned.expect("it works");
    }

    let loaded = db.load(CHAT).await.expect("it works");
    let numbers: Vec<_> = loaded.entries.iter().map(|entry| entry.number.0).collect();
    assert_eq!(numbers, [1, 2, 3]);
    assert_eq!(loaded.entries, saved);
    assert_eq!(loaded.pinned, [EntryNumber(1)]);
    assert_eq!(db.pinned(CHAT).await, Ok(vec![EntryNumber(1)]));
    assert_eq!(loaded.compactions, [compaction]);
    assert_eq!(loaded.app_settings, Some(settings));
}

#[tokio::test]
async fn nothing_is_saved_when_an_entry_was_missed() {
    let (db, _) = Watch::database();
    talk(&db, CHAT, &["one", "two"]).await;
    for after in [None, number(1), number(3)] {
        let added = db.add(CHAT, after, RUN, vec![user("three")]).await;
        assert_eq!(added, Err(StoreError::OutOfDate));
    }
    assert_eq!(db.load(CHAT).await.expect("it works").entries.len(), 2);
}

#[tokio::test]
async fn a_chat_has_to_begin_and_an_unknown_one_is_empty() {
    let (db, _) = Watch::database();
    assert!(db.add(CHAT, None, RUN, vec![user("one")]).await.is_err());
    assert_eq!(db.load(CHAT).await, Ok(StoredConversation::default()));
}

#[tokio::test]
async fn the_list_has_the_chats_of_the_user_last_used_first() {
    let (db, watch) = Watch::database();
    let long = "ä".repeat(100);
    talk(&db, CHAT, &[&long, "two"]).await;
    watch.pass(Duration::from_secs(1));
    talk(&db, OTHER, &["later"]).await;
    let agent = ConversationId(Uuid::from_u128(9));
    let empty = ConversationId(Uuid::from_u128(8));
    let begun = db.begin(agent, ChatKind::SubAgentOf(CHAT)).await;
    begun.expect("it works");
    let added = db.add(agent, None, RUN, vec![user("task")]).await;
    added.expect("it works");
    db.begin(empty, ChatKind::User).await.expect("it works");

    let list = db.list().await.expect("it works");
    let chats: Vec<_> = list.iter().map(|chat| chat.conversation).collect();
    assert_eq!(chats, [OTHER, CHAT]);
    assert_eq!(
        (list[1].title.as_str(), list[1].messages),
        (&*"ä".repeat(80), 2)
    );
    assert_eq!(
        list[0].last_used,
        Timestamp::UNIX_EPOCH + Duration::from_secs(1)
    );

    let added = db.add(CHAT, number(2), RUN, vec![user("three")]).await;
    added.expect("it works");
    watch.pass(Duration::from_secs(1));
    let added = db.add(CHAT, number(3), RUN, vec![user("four")]).await;
    added.expect("it works");
    let list = db.list().await.expect("it works");
    assert_eq!((list[0].conversation, list[0].messages), (CHAT, 4));
}

#[tokio::test]
async fn pinned_chats_come_first_without_changing_last_used_or_entry_pins() {
    let (db, watch) = Watch::database();
    talk(&db, CHAT, &["first"]).await;
    watch.pass(Duration::from_secs(1));
    talk(&db, OTHER, &["second"]).await;
    let before = db.list().await.expect("list");
    db.set_chat_pinned(CHAT, ChatPin::Pinned)
        .await
        .expect("pin");
    let list = db.list().await.expect("list");
    assert_eq!(
        (list[0].conversation, list[0].pinned, list[0].last_used),
        (CHAT, true, before[1].last_used)
    );
    assert!(db.pinned(CHAT).await.expect("entry pins").is_empty());
    db.set_chat_pinned(CHAT, ChatPin::Unpinned)
        .await
        .expect("unpin");
    assert_eq!(db.list().await.expect("list")[0].conversation, OTHER);
    assert!(db
        .set_chat_pinned(ConversationId(Uuid::from_u128(123)), ChatPin::Pinned)
        .await
        .is_err());
}

#[tokio::test]
async fn an_old_chat_is_taken_over_once() {
    let (db, _) = Watch::database();
    let entry = |text: &str, pinned| OldEntry {
        at: Timestamp::UNIX_EPOCH,
        entry: user(text),
        pinned,
    };
    let old = OldChat {
        entries: vec![entry("one", false), entry("two", true)],
        app_settings: Some(AppSettings(json!(1))),
    };
    db.import(CHAT, old.clone()).await.expect("it works");
    let added = db.add(CHAT, number(2), RUN, vec![user("three")]).await;
    added.expect("it goes on where the old chat ended");
    db.import(CHAT, old).await.expect("it does nothing");

    let loaded = db.load(CHAT).await.expect("it works");
    assert_eq!(loaded.entries.len(), 3);
    assert_eq!(
        (loaded.entries[0].run, loaded.entries[2].run),
        (None, Some(RUN))
    );
    assert_eq!(loaded.pinned, [EntryNumber(2)]);
    assert_eq!(loaded.app_settings, Some(AppSettings(json!(1))));
}

#[tokio::test]
async fn only_the_first_part_of_a_message_is_the_title() {
    let (db, _watch) = Watch::database();
    db.begin(CHAT, ChatKind::User).await.expect("it works");
    let parts = ["fix it", "(in the file a.rs)"].map(|text| MessagePart::Text(text.into()));
    let message = Entry::User(UserMessage {
        parts: parts.to_vec(),
    });
    let added = db.add(CHAT, None, RUN, vec![message]).await;
    added.expect("it works");
    assert_eq!(db.list().await.expect("it works")[0].title, "fix it");
}
