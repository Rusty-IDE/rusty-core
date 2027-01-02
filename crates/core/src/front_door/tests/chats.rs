//! What an app does with chats besides starting runs.

use std::sync::Arc;

use serde_json::json;
use tokio::sync::Notify;

use super::support::{bench, builder, change, integration, request, until, Turn, CHAT};
use crate::{
    context::conversation::{AppSettings, ChatPin, Pin},
    models::Freshness,
    protocol::{Entry, IntegrationName, RunEvent},
    session::DeleteError,
    storage::IdeChats,
    test_support::{model, put},
};

#[tokio::test]
async fn a_chat_is_shown_with_its_pins_settings_and_notes() {
    let bench = bench(vec![change(), Turn::Say("done")]);
    bench.run(request("change it")).await;
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    let first = chat.entries[0].number;
    let pin = bench.core.pin(CHAT, first, Pin::Pinned).await;
    pin.expect("it can be saved");
    let settings = AppSettings(json!({ "model": "large" }));
    let saved = bench.core.save_app_settings(CHAT, settings.clone()).await;
    saved.expect("it can be saved");
    let chat = bench.core.chat(CHAT).await.expect("it can be read");
    assert_eq!(
        (chat.pinned, chat.app_settings),
        (vec![first], Some(settings))
    );
    assert_eq!(chat.notes.files[0].path.as_str(), "a.txt");
}

#[tokio::test]
async fn a_chat_is_deleted_with_everything_but_not_while_a_run_uses_it() {
    let bench = bench(vec![
        change(),
        Turn::WaitFor(Arc::new(Notify::new()), "never"),
    ]);
    let mut handle = bench.start("hi").await.expect("it is let in");
    for _ in 0..2 {
        until(&mut handle, |event| {
            matches!(event, RunEvent::InputBuilt(_))
        })
        .await;
    }
    let refused = bench.core.delete_chat(CHAT).await;
    assert_eq!(refused, Err(DeleteError::InUse { by: handle.run() }));
    handle.cancel();
    handle.outcome().await;
    assert!(bench.has_originals());
    bench.core.delete_chat(CHAT).await.expect("it is free");
    assert!(!bench.has_originals());
    assert_eq!(bench.text("a.txt").as_deref(), Some("two\n"));
    assert_eq!(bench.core.chats().await, Ok(vec![]));
}

#[tokio::test]
async fn an_old_chat_is_listed_once_goes_on_and_is_deleted_with_its_file() {
    let bench = bench(vec![Turn::Say("done")]);
    let folder = bench.folder.path().join(".rusty/chats");
    let old = json!({ "messages": [{ "role": "user", "content": "long ago" }] });
    put(&folder, "old.json", old.to_string());
    let core = builder(&bench.folder, &bench.database, bench.user.clone())
        .integration(integration(&bench.script))
        .old_chats(Arc::new(IdeChats::new(folder.clone())))
        .build()
        .expect("the parts fit");
    let listed = core.chats().await.expect("they can be read");
    assert_eq!(listed[0].title, "long ago");
    core.set_chat_pinned(listed[0].conversation, ChatPin::Pinned)
        .await
        .expect("old chat can be pinned");
    let pinned = core.chats().await.expect("they can be read");
    assert_eq!(pinned.len(), 1);
    assert!(pinned[0].pinned);

    // Started without opening it first.
    let mut recipe = request("go on").build();
    recipe.conversation = listed[0].conversation;
    let handle = core.start(recipe).await.expect("it is let in");
    handle.outcome().await;
    let chat = core.chat(listed[0].conversation).await;
    let entries = chat.expect("it can be read").entries;
    let said = |entry: &Entry| matches!(entry, Entry::User(_));
    let messages = entries.iter().filter(|saved| said(&saved.entry));
    assert_eq!(messages.count(), 2);
    assert_eq!(core.chats().await.expect("they can be read").len(), 1);

    let deleted = core.delete_chat(listed[0].conversation).await;
    deleted.expect("it is free");
    assert!(!folder.join("old.json").exists());
    assert_eq!(core.chats().await, Ok(vec![]));
}

#[tokio::test]
async fn models_and_quota_come_from_the_integration() {
    let bench = bench(vec![]);
    let (name, credential) = (model().integration, model().credential);
    let list = bench.core.models(&name, &credential, Freshness::Recent);
    assert_eq!(list.await.expect("it answers").models.len(), 2);
    assert_eq!(bench.core.quota(&name, &credential).await, Ok(None));
    let nobody = IntegrationName("nobody".into());
    let list = bench.core.models(&nobody, &credential, Freshness::Recent);
    assert!(list.await.is_err());
}
