//! Reads what Chrome tells a screen reader.

use std::collections::HashMap;

use serde_json::Value;

use crate::tools::{ElementId, ElementState, PageNode};

/// What is only there to hold or draw other things. What is inside counts.
const HOLDS: [&str; 10] = [
    "none",
    "generic",
    "paragraph",
    "LabelText",
    "RootWebArea",
    "MenuListPopup",
    "LayoutTable",
    "LayoutTableRow",
    "LayoutTableCell",
    "DescriptionListContent",
];

/// What says nothing that is not said elsewhere.
const SAYS_NOTHING: [&str; 3] = ["InlineTextBox", "LineBreak", "ListMarker"];

/// What a user does something with, also when it cannot have the focus now.
const USABLE: [&str; 17] = [
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "option",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "tab",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "treeitem",
];

/// Fields for a date or a time. Their parts are drawn by the browser, and text can be typed into the whole.
const PICKS_TIME: [&str; 3] = ["Date", "DateTime", "InputTime"];

/// How deep a page is read. Real ones are far less deep.
const DEEPEST: usize = 200;

/// What is on the page, from the nodes of `Accessibility.getFullAXTree`.
pub fn nodes_of(answer: &Value) -> Vec<PageNode> {
    let nodes = answer["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let by_id = nodes
        .iter()
        .filter_map(|node| Some((node["nodeId"].as_str()?, node)));
    let by_id: HashMap<&str, &Value> = by_id.collect();
    let root = nodes.iter().find(|node| node["parentId"].is_null());
    root.map_or_else(Vec::new, |root| read(root, &by_id, 0))
}

/// The node itself, or what is inside when it only holds that.
fn read(node: &Value, by_id: &HashMap<&str, &Value>, depth: usize) -> Vec<PageNode> {
    let role = node["role"]["value"].as_str().unwrap_or("none");
    if depth > DEEPEST || SAYS_NOTHING.contains(&role) {
        return Vec::new();
    }
    let inside = node["childIds"].as_array().into_iter().flatten();
    let inside = inside.filter_map(|id| by_id.get(id.as_str()?));
    let mut children: Vec<_> = inside
        .flat_map(|child| read(child, by_id, depth + 1))
        .collect();
    let can_have_focus = property(node, "focusable").is_some_and(|value| *value == true);
    let only_holds = HOLDS.contains(&role) && (!can_have_focus || role == "RootWebArea");
    if node["ignored"] == true || only_holds {
        return children;
    }
    let name = node["name"]["value"].as_str().unwrap_or_default().trim();
    let is_text = role == "StaticText";
    if is_text && name.is_empty() {
        return Vec::new();
    }
    let value = value_of(node);
    // Most names and values are made from the text inside, which need not be told twice.
    let told = |text: &str| {
        name.contains(text) || value.as_ref().is_some_and(|value| value.contains(text))
    };
    children.retain(|child| child.role != "text" || !told(&child.name));
    if PICKS_TIME.contains(&role) {
        children.clear();
    }
    vec![PageNode {
        element: node["backendDOMNodeId"].as_u64().map(ElementId),
        role: if is_text {
            "text".into()
        } else {
            role.to_lowercase()
        },
        name: name.into(),
        value,
        states: states_of(node),
        usable: !is_text && (can_have_focus || USABLE.contains(&role)),
        children,
    }]
}

fn value_of(node: &Value) -> Option<String> {
    match &node["value"]["value"] {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Null | Value::Bool(_) | Value::String(_) | Value::Array(_) | Value::Object(_) => {
            None
        }
    }
}

fn property<'a>(node: &'a Value, name: &str) -> Option<&'a Value> {
    let properties = node["properties"].as_array()?;
    let found = properties
        .iter()
        .find(|property| property["name"] == name)?;
    Some(&found["value"]["value"])
}

fn states_of(node: &Value) -> Vec<ElementState> {
    let is = |name| property(node, name).is_some_and(|value| value == true || value == "true");
    let simple = [
        ("disabled", ElementState::Disabled),
        ("selected", ElementState::Selected),
        ("pressed", ElementState::Pressed),
        ("required", ElementState::Required),
        ("focused", ElementState::Focused),
    ];
    let simple = simple.into_iter().filter(|(name, _)| is(name));
    let checked = property(node, "checked").map(|value| match value.as_str() {
        Some("true") => ElementState::Checked,
        Some("mixed") => ElementState::PartlyChecked,
        _ if *value == true => ElementState::Checked,
        _ => ElementState::Unchecked,
    });
    let expanded = property(node, "expanded").map(|value| {
        if *value == true {
            ElementState::Expanded
        } else {
            ElementState::Collapsed
        }
    });
    let invalid = property(node, "invalid").and_then(Value::as_str);
    let invalid = invalid
        .filter(|value| *value != "false")
        .map(|_| ElementState::Invalid);
    let simple = simple.map(|(_, state)| state);
    simple
        .chain(checked)
        .chain(expanded)
        .chain(invalid)
        .collect()
}
