//! `apply_changes`.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use super::support::{call, call_in, done, failed, tools, tools_on};
use crate::{
    protocol::{
        Approval, ApprovalRequest, Approver, Reason, RunScope, ToolOutcome, ToolProblem, ToolRunner,
    },
    test_support::{path, project, put, run_scope, Answers},
    tools::{calls::Toolbox, AskingFiles, DiskFiles, Files},
};

async fn change(tools: &Toolbox, changes: Value) -> ToolOutcome {
    call(tools, "apply_changes", json!({ "changes": changes })).await
}

async fn text_of(files: &DiskFiles, name: &str) -> String {
    files.read(&path(name)).await.expect("it exists").text
}

fn replace(name: &str, old: &str, new: &str) -> Value {
    json!({ "kind": "replace", "path": name, "old_text": old, "new_text": new })
}

/// The version a tool showed.
fn version_in(text: &str) -> &str {
    let (_, version) = text.split_once("version ").expect("it shows one");
    version.split(')').next().expect("it ends")
}

#[tokio::test]
async fn one_call_makes_every_kind_of_change() {
    let (folder, files) = project(&[
        ("a.rs", "one\ntwo\nthree\nfour\n"),
        ("old.rs", "x"),
        ("same.rs", "x"),
    ]);
    let tools = tools(&files, None);
    let changes = json!([
        replace("a.rs", "two", "2"),
        replace("a.rs", "2\nthree", "2\n3\n3b"),
        { "kind": "create", "path": "new/b.rs", "text": "b\n" },
        replace("new/b.rs", "b", "c"),
        { "kind": "delete", "path": "old.rs" },
        replace("same.rs", "x", "x"),
    ]);
    let (text, facts) = done(change(&tools, changes).await);
    assert_eq!(text_of(&files, "a.rs").await, "one\n2\n3\n3b\nfour\n");
    assert_eq!(text_of(&files, "new/b.rs").await, "c\n");
    assert!(!folder.path().join("old.rs").exists());
    let lines: Vec<_> = text.lines().collect();
    assert!(
        lines[0].starts_with("a.rs: lines 2-4 changed (5 lines, version "),
        "{text}"
    );
    assert!(
        lines[1].starts_with("new/b.rs: created (1 lines, version "),
        "{text}"
    );
    assert_eq!(lines[2], "old.rs: deleted");
    assert!(lines[3].starts_with("same.rs: already as asked"), "{text}");
    assert_eq!(facts.len(), 3);
}

#[tokio::test]
async fn one_wrong_change_stops_all_and_each_is_explained() {
    let (_folder, files) = project(&[("a.rs", "x\nx\nx\nx\nx\nx\n"), ("b.rs", "b")]);
    let tools = tools(&files, None);
    let changes = json!([
        replace("b.rs", "b", "changed"),
        replace("a.rs", "x", "y"),
        replace("a.rs", "missing", "y"),
        replace("a.rs", "", "y"),
        replace("none.rs", "x", "y"),
        { "kind": "create", "path": "a.rs", "text": "" },
        { "kind": "delete", "path": "none.rs" },
    ]);
    let (problem, text) = failed(change(&tools, changes).await);
    assert_eq!(problem, ToolProblem::BadArguments);
    for expected in [
        "No file was changed.",
        "Change 2, a.rs: old_text is in the file 6 times (lines 1, 2, 3, 4, 5 and more).",
        "Change 3, a.rs: old_text is not in the file.",
        "Change 4, a.rs: old_text is empty.",
        "Change 5, none.rs: the file does not exist.",
        "Change 6, a.rs: the file exists already.",
        "Change 7, none.rs: the file does not exist.",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    assert_eq!(text_of(&files, "b.rs").await, "b");
    let (_, text) = failed(change(&tools, json!([])).await);
    assert!(text.contains("changes is empty"), "{text}");
}

#[tokio::test]
async fn every_place_is_replaced_only_when_asked() {
    let (_folder, files) = project(&[("a.rs", "x x\nx")]);
    let everywhere = json!([{ "kind": "replace", "path": "a.rs", "old_text": "x", "new_text": "", "everywhere": true }]);
    done(change(&tools(&files, None), everywhere).await);
    assert_eq!(text_of(&files, "a.rs").await, " \n");
}

#[tokio::test]
async fn windows_line_ends_stay() {
    let (_folder, files) = project(&[("a.txt", "one\r\ntwo\r\n")]);
    let tools = tools(&files, None);
    let (text, _) = done(change(&tools, json!([replace("a.txt", "one\ntwo", "1\n2\n3")])).await);
    assert_eq!(text_of(&files, "a.txt").await, "1\r\n2\r\n3\r\n");
    let rewrite = json!([{ "kind": "rewrite", "path": "a.txt", "text": "a\nb\n", "version": version_in(&text) }]);
    done(change(&tools, rewrite).await);
    assert_eq!(text_of(&files, "a.txt").await, "a\r\nb\r\n");
}

#[tokio::test]
async fn a_file_the_user_changed_is_not_rewritten() {
    let (folder, files) = project(&[("a.rs", "one")]);
    let tools = tools(&files, None);
    let (read, _) = done(call(&tools, "read_file", json!({ "path": "a.rs" })).await);
    let rewrite =
        json!([{ "kind": "rewrite", "path": "a.rs", "text": "two", "version": version_in(&read) }]);
    put(folder.path(), "a.rs", "by the user");
    let (_, text) = failed(change(&tools, rewrite.clone()).await);
    assert!(text.contains("is not its version now"), "{text}");
    assert_eq!(text_of(&files, "a.rs").await, "by the user");
    put(folder.path(), "a.rs", "one");
    done(change(&tools, rewrite).await);
    assert_eq!(text_of(&files, "a.rs").await, "two");
}

#[tokio::test]
async fn lines_that_were_only_removed_are_reported() {
    let (_folder, files) = project(&[("a.rs", "1\n2\n3\n")]);
    let (text, _) = done(change(&tools(&files, None), json!([replace("a.rs", "2\n", "")])).await);
    assert!(
        text.starts_with("a.rs: lines removed after line 1 (2 lines"),
        "{text}"
    );
}

#[test]
fn the_model_reads_what_each_argument_means() {
    let (_folder, files) = project(&[]);
    for spec in tools(&files, None).specs(&[]) {
        let schema = spec.arguments.to_string();
        assert!(!schema.contains("$ref"), "{schema}");
        assert!(
            !schema.contains("It can only be created"),
            "notes for programmers: {schema}"
        );
        let properties = spec.arguments["properties"]
            .as_object()
            .expect("it has arguments");
        for (name, about) in properties {
            assert!(about["description"].is_string(), "{:?} {name}", spec.name);
        }
    }
}

#[tokio::test]
async fn a_no_of_the_user_reaches_the_model() {
    let text = "a line\n".repeat(30);
    let (_folder, files) = project(&[("a.rs", &text), ("b.rs", "b")]);
    let no = Answers::new(Approval::Refused(Some(Reason::new("use edits"))));
    let asking: Arc<dyn Files> = Arc::new(AskingFiles::new(Arc::new(files.clone()), Arc::new(no)));
    let tools = tools_on(&asking, None);
    let both = json!([replace("b.rs", "b", "c"), { "kind": "delete", "path": "a.rs" }]);
    let (problem, said) = failed(change(&tools, both).await);
    assert_eq!(problem, ToolProblem::Refused);
    let expected = "No file was changed.\n- a.rs: the user did not allow it: 30 of its 30 lines would be lost. The \
                    reason given: use edits. Change only the parts that matter and keep the rest, or ask what they want.";
    assert_eq!(said, expected);
    assert_eq!(text_of(&files, "b.rs").await, "b");
}

/// Stops the run while the user is asked.
struct Stops;

#[async_trait]
impl Approver for Stops {
    async fn approve(&self, _: ApprovalRequest, scope: &RunScope) -> Approval {
        scope.cancel.cancel();
        Approval::Refused(None)
    }
}

#[tokio::test]
async fn stopping_while_the_user_is_asked_is_no_failure() {
    let text = "a line\n".repeat(30);
    let (_folder, files) = project(&[("a.rs", &text)]);
    let asking: Arc<dyn Files> =
        Arc::new(AskingFiles::new(Arc::new(files.clone()), Arc::new(Stops)));
    let tools = tools_on(&asking, None);
    let delete = json!({ "changes": [{ "kind": "delete", "path": "a.rs" }] });
    let outcome = call_in(&tools, "apply_changes", delete, &run_scope()).await;
    assert!(
        matches!(outcome, ToolOutcome::Stopped { .. }),
        "{outcome:?}"
    );
    assert_eq!(text_of(&files, "a.rs").await, text);
}
