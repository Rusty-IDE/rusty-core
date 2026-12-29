//! `search_codebase`.

use serde_json::json;

use super::support::{call, done, failed, tools};
use crate::{
    protocol::{Fact, ToolProblem},
    test_support::{
        fake_model::{fails, says},
        project,
    },
};

/// The places in an answer, as `file:line`.
fn places(text: &str) -> Vec<&str> {
    let hits = text.lines().filter_map(|line| line.split_once(" | "));
    hits.map(|(place, _)| place).collect()
}

#[tokio::test]
async fn lines_that_more_or_better_patterns_find_come_first() {
    let (_folder, files) = project(&[
        ("a.rs", "retry\nbackoff"),
        ("b.rs", "RetryPolicy with backoff"),
        ("c.rs", "nothing"),
    ]);
    let model = says(
        r#"{"queries":[{"pattern":"back(off|track)","regex":true},{"pattern":"retry"},{"pattern":"(","regex":true}]}"#,
    );
    let tools = tools(&files, Some(model.clone()));
    let arguments = json!({ "request": "how are failed calls repeated" });
    let (text, facts) = done(call(&tools, "search_codebase", arguments).await);
    assert_eq!(places(&text), ["b.rs:1", "a.rs:2", "a.rs:1"]);
    assert!(text.contains("b.rs:1 | RetryPolicy with backoff"), "{text}");
    let request = "how are failed calls repeated".to_owned();
    assert_eq!(facts, [Fact::Searched { text: request }]);
    assert!(model.questions()[0].contains("how are failed calls repeated"));
}

#[tokio::test]
async fn a_text_with_signs_is_not_read_as_a_pattern() {
    let (_folder, files) = project(&[("a.rs", "call(x)\ncallx")]);
    let model = says(r#"{"queries":[{"pattern":"call(x)"}]}"#);
    let arguments = json!({ "request": "calls" });
    let (text, _) = done(call(&tools(&files, Some(model)), "search_codebase", arguments).await);
    assert_eq!(places(&text), ["a.rs:1"]);
}

#[tokio::test]
async fn a_file_pattern_counts_from_the_folder_or_from_the_workspace() {
    let other = ("other/src/a.js", "needle");
    let (_folder, files) = project(&[
        ("app/src/a.js", "needle"),
        ("app/src/a.css", "needle"),
        other,
    ]);
    let tools = tools(&files, Some(says(r#"{"queries":[{"pattern":"needle"}]}"#)));
    for include in ["*.js", "src/**/*.js", "app/src/*.js", "**/*.js"] {
        let arguments = json!({ "request": "x", "path": "app", "include": include });
        let (text, _) = done(call(&tools, "search_codebase", arguments).await);
        assert_eq!(places(&text), ["app/src/a.js:1"], "{include}");
    }
}

/// In the IDE the first 150 lines of the whole workspace were taken, and the folder was looked at after that.
#[tokio::test]
async fn many_finds_elsewhere_do_not_hide_those_in_the_folder() {
    let common = "needle\n".repeat(400);
    let (_folder, files) = project(&[("a/common.rs", &common), ("z/rare.rs", "needle")]);
    let tools = tools(&files, Some(says(r#"{"queries":[{"pattern":"needle"}]}"#)));
    let arguments = json!({ "request": "x", "path": "z" });
    let (text, _) = done(call(&tools, "search_codebase", arguments).await);
    assert_eq!(places(&text), ["z/rare.rs:1"]);
    let (text, _) = done(call(&tools, "search_codebase", json!({ "request": "x" })).await);
    assert_eq!(
        places(&text).len(),
        6,
        "at most five lines of one file: {text}"
    );
}

#[tokio::test]
async fn without_help_of_a_model_the_words_of_the_request_are_searched() {
    let (_folder, files) = project(&[("a.rs", "loadSettings\nother"), ("b.rs", "with")]);
    for model in [None, Some(fails()), Some(says(r#"{"queries":[]}"#))] {
        let has_model = model.is_some();
        let arguments = json!({ "request": "Find where loadSettings works with files" });
        let (text, _) = done(call(&tools(&files, model), "search_codebase", arguments).await);
        assert_eq!(places(&text), ["a.rs:1"]);
        assert_eq!(
            text.contains("The small model did not help: "),
            has_model,
            "{text}"
        );
    }
}

#[tokio::test]
async fn the_answer_has_at_most_as_many_lines_as_asked_for() {
    let names: Vec<_> = (100..200).map(|number| format!("{number}.rs")).collect();
    let files: Vec<_> = names.iter().map(|name| (name.as_str(), "needle")).collect();
    let (_folder, files) = project(&files);
    let tools = tools(&files, None);
    for (asked, expected) in [
        (json!(null), 30),
        (json!(2), 2),
        (json!(500), 50),
        (json!(0), 1),
    ] {
        let arguments = json!({ "request": "needle", "max_results": asked });
        let (text, _) = done(call(&tools, "search_codebase", arguments).await);
        assert_eq!(places(&text).len(), expected, "{asked}");
        assert!(text.contains(&format!("({expected} of 100)")), "{text}");
    }
}

#[tokio::test]
async fn finding_nothing_is_an_answer_and_a_wrong_folder_is_a_problem() {
    let (_folder, files) = project(&[("a.rs", "x")]);
    let tools = tools(&files, None);
    let arguments = json!({ "request": "needle", "include": "*.rs" });
    let (text, _) = done(call(&tools, "search_codebase", arguments).await);
    assert!(
        text.starts_with("Nothing found in the workspace, only *.rs."),
        "{text}"
    );
    let missing = json!({ "request": "needle", "path": "missing" });
    for arguments in [missing, json!({ "request": " " })] {
        let (problem, _) = failed(call(&tools, "search_codebase", arguments).await);
        assert_eq!(problem, ToolProblem::BadArguments);
    }
}

#[tokio::test]
async fn a_request_of_short_or_common_words_is_searched_as_it_is() {
    let (_folder, files) = project(&[("a.rs", "a job"), ("b.rs", "a file")]);
    let tools = tools(&files, None);
    for (request, expected) in [("job", "a.rs:1"), ("file", "b.rs:1")] {
        let arguments = json!({ "request": request });
        let (text, _) = done(call(&tools, "search_codebase", arguments).await);
        assert_eq!(places(&text), [expected]);
    }
}
