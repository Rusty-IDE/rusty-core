//! `list_files`.

use serde_json::json;

use super::support::{call, done, failed, tools};
use crate::{protocol::ToolProblem, test_support::project};

#[tokio::test]
async fn it_shows_a_folder_or_finds_files_by_name() {
    let (_folder, files) = project(&[("a.md", ""), ("src/lib.rs", ""), ("src/run/mod.rs", "")]);
    let tools = tools(&files, None);
    let table = [
        (json!({}), "a.md\nsrc/"),
        (json!({ "path": "src" }), "src/lib.rs\nsrc/run/"),
        (json!({ "levels": 2 }), "a.md\nsrc/\nsrc/lib.rs\nsrc/run/"),
        (json!({ "only": ["*.rs"] }), "src/lib.rs\nsrc/run/mod.rs"),
        (json!({ "only": ["*.rs"], "levels": 2 }), "src/lib.rs"),
        (
            json!({ "only": ["*.py"] }),
            "Nothing found. Files that Git ignores are not shown.",
        ),
    ];
    for (arguments, expected) in table {
        let (text, _) = done(call(&tools, "list_files", arguments.clone()).await);
        assert_eq!(text, expected, "{arguments}");
    }
}

#[tokio::test]
async fn it_says_when_it_does_not_show_everything() {
    let names: Vec<_> = (0..303).map(|number| format!("{number}.txt")).collect();
    let files: Vec<_> = names.iter().map(|name| (name.as_str(), "")).collect();
    let (_folder, files) = project(&files);
    let (text, _) = done(call(&tools(&files, None), "list_files", json!({})).await);
    assert_eq!(text.lines().count(), 301);
    assert!(text.contains("[3 more are left out."), "{text}");
}

#[tokio::test]
async fn a_folder_that_is_not_there_is_a_problem() {
    let (_folder, files) = project(&[]);
    let arguments = json!({ "path": "missing" });
    let (problem, text) = failed(call(&tools(&files, None), "list_files", arguments).await);
    assert_eq!(problem, ToolProblem::BadArguments);
    assert!(
        text.starts_with("missing: the file does not exist."),
        "{text}"
    );
}
