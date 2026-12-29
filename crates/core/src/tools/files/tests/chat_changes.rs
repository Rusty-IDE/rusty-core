//! The folder with the open changes of a chat.

use std::fs;

use uuid::Uuid;

use crate::{
    protocol::{ConversationId, EntryNumber},
    test_support::project,
    tools::{ChatChanges, FileError},
};

const CHAT: ConversationId = ConversationId(Uuid::from_u128(7));

#[test]
fn the_beginning_stays_until_everything_is_forgotten() {
    let (folder, disk) = project(&[("a.rs", "a")]);
    let kept = folder.path().join(".rusty/changes");
    let changes = ChatChanges::new(&kept, CHAT, disk);
    assert_eq!(changes.first(), Ok(None));
    changes.begin(EntryNumber(3)).expect("the folder is ours");
    changes.begin(EntryNumber(5)).expect("the folder is ours");
    assert_eq!(changes.first(), Ok(Some(EntryNumber(3))));
    // The app stopped while it forgot something earlier.
    let going = kept.join(CHAT.0.to_string()).with_extension("going");
    fs::create_dir_all(going.join("originals")).expect("the folder is ours");
    changes.forget().expect("the folder is ours");
    changes.forget().expect("there is nothing to do");
    assert_eq!(changes.first(), Ok(None));
    let left = fs::read_dir(&kept).expect("it is there").count();
    assert_eq!(left, 0);
    changes.begin(EntryNumber(5)).expect("the folder is ours");
    assert_eq!(changes.first(), Ok(Some(EntryNumber(5))));
}

#[test]
fn a_damaged_note_is_an_error_and_not_a_new_beginning() {
    let (folder, disk) = project(&[]);
    let changes = ChatChanges::new(folder.path(), CHAT, disk);
    changes.begin(EntryNumber(3)).expect("the folder is ours");
    let first = folder.path().join(CHAT.0.to_string()).join("first");
    fs::write(first, "?").expect("the folder is ours");
    assert!(matches!(
        changes.begin(EntryNumber(5)),
        Err(FileError::Unavailable(_))
    ));
}
