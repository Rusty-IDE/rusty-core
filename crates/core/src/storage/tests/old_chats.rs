//! Reading the chats of the IDE.

use std::fs;

use serde_json::{json, Value};

use crate::{
    context::conversation::{OldChats, OldEntry},
    protocol::{Entry, MessagePart, StoreError},
    storage::IdeChats,
    test_support::{new_folder, put},
};

fn chat() -> Value {
    json!({
        "tabId": "agent_1", "savedAt": "2026-12-02T10:00:00.000Z", "model": "large",
        "messages": [
            { "role": "user", "content": "fix it", "timestamp": "2026-12-01T10:00:00.000Z", "pinned": true,
              "attachmentContext": "the file" },
            { "role": "console", "content": "$ ls", "timestamp": "2026-12-01T10:00:01.000Z" },
            { "role": "assistant", "content": "  " },
            { "role": "assistant" },
            7,
            { "role": "assistant", "content": "done", "timestamp": "soon" }
        ],
        "todos": [{ "content": "a", "status": "completed" }, 3, { "content": "b", "status": "pending" }]
    })
}

/// An entry in few words.
fn brief(old: &OldEntry) -> String {
    let text = if let Entry::User(message) = &old.entry {
        let texts = message.parts.iter();
        let texts: Vec<_> = texts.map(|MessagePart::Text(text)| text.as_str()).collect();
        format!("user {}", texts.join("+"))
    } else if let Entry::Reply(reply) = &old.entry {
        format!("agent {}", reply.text())
    } else if let Entry::CarriedOver(notes) = &old.entry {
        let states: Vec<_> = notes.tasks.iter().map(|task| task.state).collect();
        format!("tasks {states:?}")
    } else {
        "something else".into()
    };
    format!("{} {text} {}", old.at.format("%d"), old.pinned)
}

#[tokio::test]
async fn a_chat_is_converted_and_its_file_stays_the_same() {
    let folder = new_folder();
    let text = chat().to_string();
    put(folder.path(), "agent_1.json", &text);
    let chats = IdeChats::new(folder.path().into());
    let list = chats.list().await.expect("the folder is there");
    let id = list[0].conversation;
    assert_eq!((list[0].title.as_str(), list[0].messages), ("fix it", 1));
    assert_eq!(list[0].last_used.to_rfc3339(), "2026-12-02T10:00:00+00:00");

    let converted = chats.convert(id).await.expect("it can be read");
    let converted = converted.expect("it is there");
    let entries: Vec<_> = converted.entries.iter().map(brief).collect();
    let expected = [
        "01 user fix it+the file true",
        "02 agent done false",
        "02 tasks [Done, Open] false",
    ];
    assert_eq!(entries, expected);
    let settings = converted.app_settings.expect("there are some").0;
    assert_eq!(
        (&settings["model"], settings.get("messages")),
        (&json!("large"), None)
    );
    let after = fs::read_to_string(folder.path().join("agent_1.json"));
    assert_eq!(after.expect("it is there"), text);

    let again = IdeChats::new(folder.path().into()).list().await;
    assert_eq!(again.expect("it works")[0].conversation, id);
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_listed_and_kept() {
    let folder = new_folder();
    put(folder.path(), "broken.json", "{ \"messages\": [");
    put(folder.path(), "chats.db", "something else");
    let chats = IdeChats::new(folder.path().into());
    let list = chats.list().await.expect("the folder is there");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "Cannot be read: broken.json");
    let converted = chats.convert(list[0].conversation).await;
    assert!(matches!(converted, Err(StoreError::Damaged(_))));
    assert!(folder.path().join("broken.json").exists());
}

#[tokio::test]
async fn the_list_follows_the_files() {
    let folder = new_folder();
    let chats = IdeChats::new(folder.path().join("chats"));
    assert_eq!(chats.list().await, Ok(vec![]), "there is no folder yet");
    put(folder.path(), "chats/a.json", chat().to_string());
    let mut newer = chat();
    newer["savedAt"] = json!("2026-12-03T10:00:00.000Z");
    put(folder.path(), "chats/b.json", newer.to_string());
    let list = chats.list().await.expect("the folder is there");
    assert_eq!(list.len(), 2);
    assert!(list[0].last_used > list[1].last_used);

    newer["messages"][0]["content"] = json!("changed");
    put(folder.path(), "chats/b.json", newer.to_string());
    let file = fs::File::options()
        .write(true)
        .open(folder.path().join("chats/b.json"));
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    file.and_then(|file| file.set_modified(later))
        .expect("the file is ours");
    let changed = chats.list().await.expect("the folder is there");
    assert_eq!(changed[0].title, "changed");

    chats
        .delete(changed[0].conversation)
        .await
        .expect("it works");
    chats
        .delete(changed[0].conversation)
        .await
        .expect("it is gone already");
    assert_eq!(chats.list().await.expect("it works").len(), 1);
    assert_eq!(chats.convert(changed[0].conversation).await, Ok(None));
}
