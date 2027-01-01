//! Finishing tasks.

use serde_json::{json, Value};

use super::{bench, CHANGE};

fn task(name: &str) -> Value {
    json!({ "change": CHANGE, "task": name })
}

#[tokio::test]
async fn a_task_is_ticked_when_its_check_passes() {
    let bench = bench(&[]);
    let (tasks, change) = (format!("{CHANGE}/tasks.md"), format!("{CHANGE}/change.md"));
    let text = bench.failed("finish_task", task("T2")).await;
    assert!(text.contains("T2 comes after T1"), "{text}");
    let text = bench.done("finish_task", task("T1")).await;
    assert!(text.contains("\"Phase 2: Refuse\" comes next"), "{text}");
    let after = bench.read(&tasks).expect("it is there");
    assert!(after.contains("- [x] **T1**") && after.contains("- [ ] **T2**"));
    let change = bench.read(&change).expect("it is there");
    assert!(
        change.contains("status: building") && change.ends_with("Building.\n"),
        "{change}"
    );

    let text = bench.failed("finish_task", task("T2")).await;
    assert!(
        text.contains("`grep empty store.txt` did not pass"),
        "{text}"
    );
    assert_eq!(bench.read(&tasks), Some(after));
    crate::test_support::put(bench.folder.path(), "store.txt", "name empty");
    let text = bench.done("finish_task", task("T2")).await;
    assert!(text.contains("All tasks are ticked"), "{text}");
}

#[tokio::test]
async fn a_task_without_a_check_is_never_ticked() {
    let tasks = format!("{CHANGE}/tasks.md");
    let bench = bench(&[(&tasks, "- [ ] **T1** Look.\n- [x] **T2** Done.\n")]);
    for (name, expected) in [
        ("T1", "has no command that checks it"),
        ("T2", "ticked already"),
        ("T7", "Open are: T1."),
    ] {
        let text = bench.failed("finish_task", task(name)).await;
        assert!(text.contains(expected), "{text}");
    }
}
