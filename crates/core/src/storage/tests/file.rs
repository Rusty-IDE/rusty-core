//! The file itself.

use std::{fs, path::Path};

use rusqlite::Connection;

use super::{number, talk, user, CHAT, RUN};
use crate::{
    context::conversation::{ChatPin, ConversationStore},
    protocol::StoreError,
    storage::Database,
    test_support::{new_folder, Watch},
};

fn open(file: &Path) -> Result<Database, StoreError> {
    Database::open(file, Watch::database().1)
}

#[tokio::test]
async fn a_file_is_private_ignored_by_git_and_opened_again() {
    let folder = new_folder();
    let file = folder.path().join(".rusty/chats/chats.db");
    let saved = talk(&open(&file).expect("it is created"), CHAT, &["one"]).await;
    let again = open(&file).expect("it is there");
    again
        .set_chat_pinned(CHAT, ChatPin::Pinned)
        .await
        .expect("pin");
    drop(again);
    let again = open(&file).expect("it is there");
    assert!(again.list().await.expect("list")[0].pinned);
    assert_eq!(again.load(CHAT).await.expect("it works").entries, saved);
    let ignored = fs::read_to_string(folder.path().join(".rusty/chats/.gitignore"));
    assert_eq!(ignored.expect("it is there"), "*\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&file).expect("it is there").permissions();
        assert_eq!(mode.mode() & 0o777, 0o600);
    }
}

#[tokio::test]
async fn version_one_is_upgraded_without_losing_chats() {
    let folder = new_folder();
    let file = folder.path().join("chats.db");
    let db = open(&file).expect("created");
    let saved = talk(&db, CHAT, &["one"]).await;
    drop(db);
    let connection = Connection::open(&file).expect("open");
    connection
        .execute_batch("ALTER TABLE chats DROP COLUMN list_pinned; PRAGMA user_version = 1;")
        .expect("old schema");
    drop(connection);
    let db = open(&file).expect("upgrade");
    assert_eq!(db.load(CHAT).await.expect("load").entries, saved);
    assert!(!db.list().await.expect("list")[0].pinned);
    db.set_chat_pinned(CHAT, ChatPin::Pinned)
        .await
        .expect("pin");
}

#[tokio::test]
async fn two_windows_cannot_overwrite_each_other() {
    let folder = new_folder();
    let file = folder.path().join("chats.db");
    let (one, two) = tokio::join!(async { open(&file) }, async { open(&file) });
    let (one, two) = (one.expect("it opens"), two.expect("it opens"));
    talk(&one, CHAT, &["one"]).await;
    let (first, second) = tokio::join!(
        one.add(CHAT, number(1), RUN, vec![user("a")]),
        two.add(CHAT, number(1), RUN, vec![user("b")]),
    );
    let results = [first.is_ok(), second.is_ok()];
    assert!(results == [true, false] || results == [false, true]);
    let refused = first.and(second);
    assert_eq!(refused, Err(StoreError::OutOfDate));
    assert_eq!(two.load(CHAT).await.expect("it works").entries.len(), 2);
}

#[tokio::test]
async fn what_is_newer_or_damaged_is_not_touched() {
    let folder = new_folder();
    let file = folder.path().join("chats.db");
    let db = open(&file).expect("it is created");
    talk(&db, CHAT, &["one"]).await;
    drop(db);
    let change = |sql: &str| {
        let connection = Connection::open(&file).expect("it is there");
        connection.execute_batch(sql).expect("it can be changed");
    };
    let loaded = |file: &Path| {
        let db = open(file);
        async move { db?.load(CHAT).await }
    };
    change("UPDATE entries SET format = 2");
    assert_eq!(loaded(&file).await, Err(StoreError::NewerFormat));
    change("UPDATE entries SET format = 1, data = '{'");
    assert!(matches!(loaded(&file).await, Err(StoreError::Damaged(_))));
    change("PRAGMA user_version = 99");
    assert_eq!(loaded(&file).await, Err(StoreError::NewerFormat));

    let other = folder.path().join("other.db");
    fs::write(&other, "not a database at all, only some text").expect("the folder is ours");
    assert!(matches!(loaded(&other).await, Err(StoreError::Damaged(_))));
    let text = fs::read_to_string(&other).expect("it is there");
    assert!(text.starts_with("not a database"));
}
