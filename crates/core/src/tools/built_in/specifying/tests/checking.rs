//! Checking the spec and the tasks.

use serde_json::json;

use super::{bench, CHANGE, SPEC, TASKS};

#[tokio::test]
async fn a_change_that_is_ready_is_told_so() {
    let bench = bench(&[]);
    let which = json!({ "change": CHANGE });
    let text = bench.done("check_spec", which.clone()).await;
    assert!(
        text.starts_with("READY. The form is right: 1 requirements with 2 criteria."),
        "{text}"
    );
    let text = bench.done("check_tasks", which).await;
    assert!(
        text.starts_with("READY. Each of the 2 criteria has a task"),
        "{text}"
    );
}

#[tokio::test]
async fn what_is_wrong_is_a_list() {
    let spec = SPEC.replace("adds", "changes");
    let tasks = TASKS.replace("(C2)", "(C1)");
    let (spec_file, tasks_file) = (format!("{CHANGE}/spec.md"), format!("{CHANGE}/tasks.md"));
    let albums = "# Albums\n### Requirement: Names\n";
    let bench = bench(&[
        (&spec_file, &spec),
        (&tasks_file, &tasks),
        ("specs/capabilities/photo-albums/spec.md", albums),
    ]);
    let which = json!({ "change": CHANGE });
    let text = bench.done("check_spec", which.clone()).await;
    let expected = "NOT READY. Correct these, and check again:\n- The capability photo-albums has no requirement \"Album names\". It \
                    has \"Names\".";
    assert_eq!(text, expected);
    let text = bench.done("check_tasks", which).await;
    assert!(text.contains("- No task names C2."), "{text}");
}

#[tokio::test]
async fn only_the_folder_of_a_change_will_do() {
    let bench = bench(&[]);
    let text = bench
        .failed("check_spec", json!({ "change": "specs" }))
        .await;
    assert!(text.contains("is not the folder of a change"), "{text}");
    let missing = json!({ "change": "specs/changes/0009-no" });
    let text = bench.failed("check_tasks", missing).await;
    assert!(text.contains("0009-no/spec.md"), "{text}");
}
