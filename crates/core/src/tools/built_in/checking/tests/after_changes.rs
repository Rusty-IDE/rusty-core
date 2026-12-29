//! The check after `apply_changes`.

use serde_json::{json, Value};

use super::support::{bench, ended, exit, Bench};
use crate::{
    protocol::{Access, CheckCovers, Fact, ToolOutcome},
    tools::{CommandEnd, CommandError},
};

const FILES: &[(&str, &str)] = &[
    (
        "app/package.json",
        r#"{ "scripts": { "test": "vitest run", "typecheck": "tsc" } }"#,
    ),
    ("app/src-tauri/Cargo.toml", ""),
    ("app/src-tauri/tauri.conf.json", "{}"),
    ("go/go.mod", ""),
    ("app/old.test.ts", ""),
];

fn create(path: &str) -> Value {
    json!({ "kind": "create", "path": path, "text": "x\n" })
}

async fn change(bench: &Bench, changes: Value) -> String {
    bench
        .read("apply_changes", json!({ "changes": changes }))
        .await
        .0
}

#[tokio::test]
async fn only_what_the_files_belong_to_is_checked_once() {
    let bench = bench(FILES, vec![]);
    let text = change(
        &bench,
        json!([create("app/a.ts"), create("app/b.ts"), create("go/a.go")]),
    )
    .await;
    assert_eq!(
        bench.ran(),
        ["npm run typecheck (app)", "go vet ./... (go)"]
    );
    assert!(text.starts_with("app/a.ts: created"), "{text}");
    assert!(
        text.ends_with("PASSED: compile in app\nnpm run typecheck: passed\nPASSED: compile in go\ngo vet ./...: passed"),
        "{text}"
    );
    let both = json!([create("app/c.ts"), create("go/b.go")]);
    let (_, facts) = bench
        .read("apply_changes", json!({ "changes": both }))
        .await;
    let covers = facts.iter().filter_map(|fact| {
        if let Fact::CheckRan { covers, .. } = fact {
            Some(*covers)
        } else {
            None
        }
    });
    // The app has a second half that was not compiled.
    let covers: Vec<_> = covers.collect();
    assert_eq!(covers, [CheckCovers::Part, CheckCovers::Everything]);
    bench.ran();
    change(&bench, json!([create("app/src-tauri/a.rs")])).await;
    assert_eq!(bench.ran(), ["cargo check --all-targets (app/src-tauri)"]);
}

#[tokio::test]
async fn documents_are_not_checked_and_unknown_code_is_told() {
    let bench = bench(FILES, vec![]);
    let text = change(
        &bench,
        json!([
            create("app/README.md"),
            create(".rusty/x.toml"),
            create("LICENSE")
        ]),
    )
    .await;
    assert_eq!(text.lines().count(), 3, "{text}");
    let text = change(&bench, json!([create("tools/a.zig")])).await;
    assert!(
        text.ends_with("No quick check is known for tools/a.zig."),
        "{text}"
    );
    assert_eq!(bench.ran(), [""; 0]);
}

#[tokio::test]
async fn errors_of_the_changed_files_come_first_and_the_changes_stay() {
    let other =
        (0..50).map(|line| format!("old.test.ts({line},1): error TS1: other problem here\n"));
    let output = other.collect::<String>() + "a.ts(1,1): error TS2: mine\n";
    let bench = bench(FILES, vec![("npm", exit(2, &output))]);
    let changes = json!({ "changes": [create("app/a.ts")] });
    let ToolOutcome::Done { text, facts } = bench.call("apply_changes", changes).await else {
        panic!("the change was made");
    };
    assert!(
        text.contains("exit code 2\n- app/a.ts:1: error TS2: mine\n- app/old.test.ts:0:"),
        "{text}"
    );
    assert!(bench.folder.path().join("app/a.ts").exists());
    let is_change = |fact: &&Fact| matches!(fact, Fact::FileChanged { .. });
    assert_eq!(facts.iter().filter(is_change).count(), 1);
    assert_eq!(facts.len(), 3);
}

#[tokio::test]
async fn changed_test_files_run_when_asked() {
    let bench = bench(FILES, vec![]);
    let changes = json!([create("app/a.test.ts"), create("app/b.ts"), { "kind": "delete", "path": "app/old.test.ts" }]);
    let (text, _) = bench
        .read(
            "apply_changes",
            json!({ "changes": changes, "check": "test" }),
        )
        .await;
    assert_eq!(
        bench.ran(),
        ["npm run typecheck (app)", "npm run test -- a.test.ts (app)"],
        "{text}"
    );
    change(&bench, json!([create("app/c.test.ts")])).await;
    assert_eq!(bench.ran(), ["npm run typecheck (app)"]);
}

#[tokio::test]
async fn a_slow_check_is_tried_only_once() {
    let bench = bench(FILES, vec![("npm", ended(CommandEnd::TookTooLong, ""))]);
    let text = change(&bench, json!([create("app/a.ts")])).await;
    assert!(text.contains("DID NOT RUN: compile in app"), "{text}");
    let text = change(&bench, json!([create("app/b.ts"), create("go/a.go")])).await;
    assert!(
        text.contains("Not run now, use run_check when you are done: npm run typecheck in app."),
        "{text}"
    );
    assert_eq!(
        bench.ran(),
        ["npm run typecheck (app)", "go vet ./... (go)"]
    );
}

#[tokio::test]
async fn without_commands_the_change_is_made_and_the_check_is_missing() {
    let bench = bench(FILES, vec![]);
    let changes = json!({ "changes": [create("app/a.ts")] });
    let text = bench.read_without(changes, Access::RunCommands).await;
    assert!(
        text.ends_with("No check ran, because commands cannot run here."),
        "{text}"
    );
    assert_eq!(bench.ran(), [""; 0]);
    assert!(bench.folder.path().join("app/a.ts").exists());
}

#[tokio::test]
async fn a_stop_during_the_check_still_reports_the_changes() {
    let bench = bench(FILES, vec![("npm", Err(CommandError::Cancelled))]);
    bench.scope.cancel.cancel();
    let changes = json!({ "changes": [create("app/a.ts")] });
    let ToolOutcome::Stopped { facts } = bench.call("apply_changes", changes).await else {
        panic!("it was stopped");
    };
    // It was stopped before anything was written.
    assert_eq!(facts, []);
}

#[tokio::test]
async fn many_projects_are_not_all_checked_at_once() {
    let manifests: Vec<_> = (0..6).map(|number| format!("p{number}/go.mod")).collect();
    let files: Vec<_> = manifests.iter().map(|path| (path.as_str(), "")).collect();
    let bench = bench(&files, vec![]);
    let changes: Vec<_> = (0..6)
        .map(|number| create(&format!("p{number}/a.go")))
        .collect();
    let text = change(&bench, json!(changes)).await;
    assert_eq!(bench.ran().len(), 4);
    assert_eq!(text.matches("Not run now").count(), 2, "{text}");
}
