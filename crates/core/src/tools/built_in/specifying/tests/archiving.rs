//! Archiving a change.

use chrono::Local;
use serde_json::json;

use super::{bench, CHANGE, TASKS};

const CAPABILITY: &str = "specs/capabilities/photo-albums/spec.md";

#[tokio::test]
async fn a_built_change_is_moved_and_its_requirements_stay() {
    let of = |name: &str| format!("{CHANGE}/{name}");
    let tasks = TASKS.replace("- [ ]", "- [x]");
    let bench = bench(&[
        (&of("tasks.md"), &tasks),
        (&of("verification.md"), "- C1: met.\n- C2: met.\n"),
        (&of("notes/T1.md"), "Mine.\n"),
    ]);
    let text = bench
        .failed("archive_change", json!({ "change": CHANGE }))
        .await;
    assert!(text.contains("photo-albums is new"), "{text}");
    assert!(bench.read(&of("spec.md")).is_some(), "nothing was moved");

    let purposes = json!({ "photo-albums": "Keep photos together." });
    let arguments = json!({ "change": CHANGE, "purposes": purposes });
    bench.done("archive_change", arguments).await;
    let capability = bench.read(CAPABILITY).expect("it is new");
    let begins = "# Photo albums\n\nPurpose: Keep photos together.\n\n## Requirements\n\n### Requirement: Album names\n";
    assert!(capability.starts_with(begins), "{capability}");
    let archive = format!("specs/archive/{}-0001-albums", Local::now().date_naive());
    let change = bench
        .read(&format!("{archive}/change.md"))
        .expect("it was moved");
    assert!(change.contains("status: archived"), "{change}");
    for file in ["spec.md", "notes/T1.md"] {
        assert!(bench.read(&format!("{archive}/{file}")).is_some(), "{file}");
        assert!(bench.read(&of(file)).is_none(), "{file}");
    }
}

#[tokio::test]
async fn what_is_open_is_archived_only_when_the_user_agrees() {
    let bench = bench(&[(CAPABILITY, "# Albums\n")]);
    let text = bench
        .failed("archive_change", json!({ "change": CHANGE }))
        .await;
    assert!(text.contains("- Not ticked: T1 Keep it."), "{text}");
    assert!(
        text.contains("- verification.md does not say anything about C1, C2."),
        "{text}"
    );
    let agreed = json!({ "change": CHANGE, "user_agreed": "yes, we do not need it" });
    bench.done("archive_change", agreed).await;
    assert!(bench.read(&format!("{CHANGE}/change.md")).is_none());
}
