//! What is read from the answer of Chrome.

use serde_json::{json, Value};

use crate::tools::{browser::chrome::nodes_of, ElementId, ElementState, PageNode};

fn node(id: &str, parent: Option<&str>, role: &str, name: &str, children: &[&str]) -> Value {
    json!({
        "nodeId": id, "parentId": parent, "ignored": false, "role": { "value": role }, "name": { "value": name },
        "childIds": children, "backendDOMNodeId": id.parse::<u64>().expect("a number"), "properties": [],
    })
}

fn leaf(id: u64, role: &str, name: &str) -> PageNode {
    PageNode {
        element: Some(ElementId(id)),
        role: role.into(),
        name: name.into(),
        usable: role != "text",
        ..PageNode::default()
    }
}

#[test]
fn only_what_says_something_is_kept() {
    let mut button = node("5", Some("2"), "button", "Save now", &["6"]);
    button["properties"] = json!([
        { "name": "disabled", "value": { "value": true } },
        { "name": "invalid", "value": { "value": "false" } },
        { "name": "focusable", "value": { "value": true } },
    ]);
    let mut field = node("7", Some("2"), "textbox", "Email", &["8"]);
    field["value"] = json!({ "value": "a@b.c" });
    field["properties"] = json!([{ "name": "invalid", "value": { "value": "true" } }]);
    let answer = json!({ "nodes": [
        node("1", None, "RootWebArea", "Title", &["2"]),
        node("2", Some("1"), "generic", "", &["3", "5", "7", "99"]),
        node("3", Some("2"), "paragraph", "", &["4"]),
        node("4", Some("3"), "StaticText", "Hello", &[]),
        button,
        node("6", Some("5"), "StaticText", "Save now", &[]),
        field,
        node("8", Some("7"), "InlineTextBox", "a@b.c", &[]),
    ]});
    let text = leaf(4, "text", "Hello");
    let button = PageNode {
        states: vec![ElementState::Disabled],
        ..leaf(5, "button", "Save now")
    };
    let field = PageNode {
        value: Some("a@b.c".into()),
        states: vec![ElementState::Invalid],
        ..leaf(7, "textbox", "Email")
    };
    assert_eq!(nodes_of(&answer), [text, button, field]);
}

#[test]
fn an_answer_that_makes_no_sense_gives_nothing() {
    assert!(nodes_of(&json!({})).is_empty());
    assert!(nodes_of(&json!({ "nodes": [1, "a", {}] })).is_empty());
    // A node that is inside itself does not go on for ever.
    let endless = json!({ "nodes": [node("1", None, "generic", "", &["1"])] });
    assert!(nodes_of(&endless).is_empty());
}
