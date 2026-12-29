//! The case file, as the model uses it.

use std::{fs, path::Path};

use serde_json::{json, Value};
use tempfile::TempDir;

use super::CaseFile;
use crate::{
    protocol::{CallId, CaseStatus, Fact, Tool, ToolCall, ToolName, ToolOutcome},
    test_support::{new_folder, put, run_scope},
    tools::Typed,
};

mod old_cases;
mod rules;

/// A project whose cases a test writes.
struct Bench(TempDir);

impl Bench {
    fn new() -> Self {
        Self(new_folder())
    }

    async fn call(&self, arguments: Value) -> ToolOutcome {
        let tool = Typed::new(CaseFile::new(self.0.path().into()));
        let call = ToolCall {
            call: CallId("1".into()),
            tool: ToolName("case_file".into()),
            arguments,
        };
        tool.run(call, &run_scope()).await
    }

    /// Begins a case with these steps, and gives its id.
    async fn begin(&self, more: &[Value]) -> String {
        let open =
            json!({ "kind": "open", "title": "Login hangs", "question": "Why does it hang?" });
        let steps = [&[open], more].concat();
        let outcome = self.call(json!({ "steps": steps })).await;
        let [Fact::CaseSaved { case, .. }] = outcome.facts() else {
            panic!("{outcome:?}");
        };
        case.clone()
    }

    /// What is saved in `case.json`.
    fn saved(&self, case: &str) -> Value {
        let text = self.text(case, "case.json");
        serde_json::from_str(&text).expect("it is JSON")
    }

    fn text(&self, case: &str, file: &str) -> String {
        let folder = self.0.path().join(".rusty/investigations").join(case);
        fs::read_to_string(folder.join(file)).expect("it is there")
    }

    fn folder(&self) -> &Path {
        self.0.path()
    }
}

fn claim(about: &str) -> Value {
    json!({ "kind": "claim", "statement": "The lock is held.", "about": about, "wrong_if": "it ends in a second" })
}

/// Evidence for or against H1.
fn seen(how: &str, shows: &str) -> Value {
    json!({
        "kind": "evidence", "how": how, "summary": "It waits.", "claims": ["H1"], "shows": shows,
        "from": "cargo test login"
    })
}

/// Evidence that settles H1.
fn decides(how: &str, shows: &str) -> Value {
    let mut step = seen(how, shows);
    step["decides"] = json!(true);
    step
}

fn finish() -> Value {
    json!({ "kind": "finish", "answer": "The lock is never freed." })
}

fn text(outcome: &ToolOutcome) -> &str {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => panic!("nothing stops it"),
    }
}

#[tokio::test]
async fn an_investigation_from_the_question_to_the_answer() {
    let bench = Bench::new();
    let mut run = decides("command", "supports");
    run["output"] = json!("waiting for lock");
    let case = bench.begin(&[claim("behaviour"), run]).await;
    assert!(case.ends_with("-login-hangs"), "{case}");

    let outcome = bench
        .call(json!({ "case": case, "steps": [finish()] }))
        .await;
    let expected = format!(
        "Saved.\nCase {case} (finished): Login hangs\nQuestion: Why does it hang?\n\
         H1 [confirmed] The lock is held. | for: E1*\n1 pieces of evidence. * means that something ran."
    );
    assert_eq!(text(&outcome), expected);
    let closed = Fact::CaseSaved {
        case: case.clone(),
        status: CaseStatus::Concluded,
    };
    assert_eq!(outcome.facts(), [closed]);

    assert_eq!(bench.text(&case, "evidence/E1.txt"), "waiting for lock");
    let for_people = bench.text(&case, "case.md");
    for part in [
        "# Login hangs",
        "## Answer\n\nThe lock is never freed.",
        "Wrong if: it ends in a second",
        "From: `cargo test login`",
        "[evidence/E1.txt](evidence/E1.txt)",
    ] {
        assert!(for_people.contains(part), "{part} in {for_people}");
    }
    let ignored = fs::read_to_string(bench.folder().join(".rusty/investigations/.gitignore"));
    assert!(ignored.expect("it is there").ends_with("*\n"));
}

#[tokio::test]
async fn cases_are_listed_and_read_without_changing_them() {
    let bench = Bench::new();
    let empty = bench.call(json!({})).await;
    assert_eq!(text(&empty), "There are no cases yet.");

    let (first, second) = (bench.begin(&[]).await, bench.begin(&[]).await);
    assert_eq!(second, format!("{first}-2"));
    let list = bench.call(json!({})).await;
    assert!(text(&list).starts_with("2 cases, the latest first:\n- "));
    assert!(text(&list).contains(&format!("- {first} (open): Login hangs")));

    let mut older = bench.saved(&first);
    older["updated_at"] = json!("2026-01-01T00:00:00Z");
    let file = format!(".rusty/investigations/{first}/case.json");
    put(bench.folder(), &file, older.to_string());
    let list = bench.call(json!({})).await;
    let last = format!("- {first} (open): Login hangs");
    assert!(text(&list).ends_with(&last), "{}", text(&list));

    let before = bench.saved(&first);
    let read = bench.call(json!({ "case": first })).await;
    assert!(text(&read).starts_with(&format!("Case {first} (open)")));
    assert_eq!(read.facts(), []);
    assert_eq!(bench.saved(&first), before);
}

#[tokio::test]
async fn an_id_is_never_a_path() {
    let bench = Bench::new();
    put(bench.folder(), "secret/case.json", "{}");
    for id in ["../../secret", "", "/etc", "missing"] {
        let outcome = bench.call(json!({ "case": id })).await;
        assert_eq!(text(&outcome), format!("There is no case \"{id}\"."));
    }
}
