//! Asking the small model.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use super::support::{call_in, tools};
use crate::{
    protocol::{StopReason, ToolOutcome},
    test_support::{
        fake_model::{ends_with, says},
        project, run_scope, watched_run_scope,
    },
    tools::built_in::{request_words::words_of, small_model::ask},
};

#[derive(Debug, PartialEq, Deserialize, JsonSchema)]
struct Answer {
    count: u32,
}

#[tokio::test]
async fn only_a_complete_answer_in_the_right_form_counts() {
    let finished = StopReason::Finished;
    let table = [
        (r#"{"count":3}"#, finished.clone(), true),
        ("```json\n{\"count\":3}\n```", finished.clone(), true),
        (r#"{"count":3}"#, StopReason::OutputLimit, false),
        (r#"{"count":"three"}"#, finished.clone(), false),
        ("} three {", finished, false),
    ];
    for (text, stop, is_good) in table {
        let model = ends_with(text, stop);
        let answer =
            ask::<Answer>(model.as_ref(), "Count.", "How many?".into(), &run_scope()).await;
        assert_eq!(
            answer.ok(),
            is_good.then_some(Answer { count: 3 }),
            "{text}"
        );
    }
}

#[tokio::test]
async fn its_reply_is_not_shown_in_the_chat() {
    let (scope, mut seen) = watched_run_scope();
    let model = says(r#"{"count":3}"#);
    let answer = ask::<Answer>(model.as_ref(), "Count.", "How many?".into(), &scope).await;
    assert!(answer.is_ok());
    assert!(seen.try_recv().is_err());
}

#[tokio::test]
async fn a_stopped_call_says_so_and_does_not_go_on_without_the_model() {
    let long = "line\n".repeat(400);
    let (_folder, files) = project(&[("long.rs", &long)]);
    let tools = tools(&files, Some(says("")));
    let scope = run_scope();
    scope.cancel.cancel();
    for (name, arguments) in [
        ("read_file", json!({ "path": "long.rs", "request": "line" })),
        ("search_codebase", json!({ "request": "line" })),
        ("list_files", json!({})),
        (
            "apply_changes",
            json!({ "changes": [{ "kind": "create", "path": "a", "text": "" }] }),
        ),
    ] {
        let outcome = call_in(&tools, name, arguments, &scope).await;
        assert_eq!(
            outcome,
            ToolOutcome::Stopped { facts: Vec::new() },
            "{name}"
        );
    }
}

#[test]
fn the_words_of_a_request_are_those_that_can_be_in_code() {
    let request =
        "Find where the load_settings function reads settings.json, and load_settings errors";
    assert_eq!(
        words_of(request, 3),
        ["load_settings", "settings", "errors"]
    );
}
