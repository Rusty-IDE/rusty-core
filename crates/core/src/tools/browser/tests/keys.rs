//! What is sent for a key.

use serde_json::json;

use crate::tools::browser::chrome::key;

#[test]
fn letters_and_named_keys_type_something_and_shortcuts_do_not() {
    let expected = json!({ "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "modifiers": 0, "text": "\r" });
    assert_eq!(key("enter"), Ok(expected));
    let expected =
        json!({ "key": "a", "code": "KeyA", "windowsVirtualKeyCode": 65, "modifiers": 2 });
    assert_eq!(key("Control+a"), Ok(expected));
    let plus = key("Control+Shift++").expect("it is known");
    assert_eq!(
        (&plus["key"], &plus["modifiers"]),
        (&json!("+"), &json!(10))
    );
    assert_eq!(key("+").expect("it is known")["text"], "+");
    assert_eq!(key("Shift+A").expect("it is known")["text"], "A");
    assert_eq!(key("Space").expect("it is known")["key"], " ");
}

#[test]
fn an_unknown_key_is_told_with_the_known_ones() {
    for name in ["Return", "Hyper+a", ""] {
        let why = key(name).expect_err("it is unknown");
        assert!(why.contains("Enter, Tab, Escape"), "{why}");
    }
}
