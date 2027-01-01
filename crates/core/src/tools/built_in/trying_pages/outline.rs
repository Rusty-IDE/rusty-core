//! Writes a page as text.

use super::numbers::Numbers;
use crate::tools::{ElementState, PageNode, PageTree};

/// The longest name or text that is shown, in letters.
const LONGEST: usize = 300;

/// The page with one line for each thing on it, and what is inside something indented below it.
pub fn outline(tree: &PageTree, numbers: &mut Numbers) -> String {
    let mut lines = vec![format!("{} ({})", tree.address, quoted(&tree.title))];
    if tree.nodes.is_empty() {
        lines.push("There is nothing on it.".into());
    }
    write(&tree.nodes, 0, numbers, &mut lines);
    lines.join("\n")
}

fn write(nodes: &[PageNode], depth: usize, numbers: &mut Numbers, lines: &mut Vec<String>) {
    for node in nodes {
        let mut line = "  ".repeat(depth);
        if let Some(element) = node.element.filter(|_| node.usable) {
            line += &format!("[e{}] ", numbers.of(element));
        }
        line += &node.role;
        if !node.name.is_empty() {
            line += &format!(" {}", quoted(&node.name));
        }
        if let Some(value) = &node.value {
            line += &format!(" = {}", quoted(value));
        }
        if !node.states.is_empty() {
            let states: Vec<_> = node.states.iter().map(|state| in_words(*state)).collect();
            line += &format!(" ({})", states.join(", "));
        }
        lines.push(line);
        write(&node.children, depth + 1, numbers, lines);
    }
}

/// In quotes, on one line, and cut when it is long.
pub fn quoted(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let text = words.join(" ");
    let short: String = text.chars().take(LONGEST).collect();
    let more = if short.len() < text.len() { "…" } else { "" };
    format!("\"{short}{more}\"")
}

pub fn in_words(state: ElementState) -> &'static str {
    match state {
        ElementState::Disabled => "disabled",
        ElementState::Checked => "checked",
        ElementState::Unchecked => "not checked",
        ElementState::PartlyChecked => "partly checked",
        ElementState::Expanded => "expanded",
        ElementState::Collapsed => "collapsed",
        ElementState::Selected => "selected",
        ElementState::Pressed => "pressed",
        ElementState::Required => "required",
        ElementState::Invalid => "invalid",
        ElementState::Focused => "focused",
    }
}
