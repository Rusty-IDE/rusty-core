//! What the tools are called.

use crate::mcp::names::tool_name;

#[test]
fn a_name_says_the_server_and_the_tool() {
    assert_eq!(tool_name("jira", "getIssue").0, "mcp__jira__getIssue");
}

#[test]
fn a_name_providers_refuse_is_changed_and_stays_different_from_others() {
    let long = "x".repeat(80);
    let names = [
        tool_name("my jira", "get.issue").0,
        tool_name("my jira", "get issue").0,
        tool_name("jira", &format!("{long}1")).0,
        tool_name("jira", &format!("{long}2")).0,
        tool_name("жира", "issue").0,
    ];
    for (place, name) in names.iter().enumerate() {
        let allowed = |letter: char| letter.is_ascii_alphanumeric() || "_-".contains(letter);
        assert!(name.len() <= 64 && name.chars().all(allowed), "{name}");
        assert!(!names[..place].contains(name), "{name}");
    }
}
