//! Cases of the old core, and what its readers need.

use serde_json::json;

use super::{claim, decides, finish, Bench};
use crate::test_support::put;

#[tokio::test]
async fn an_old_case_goes_on_and_keeps_everything_it_had() {
    let old = json!({
        "id": "20261206-login", "title": "Login", "question": "Why?",
        "target": { "kind": "mixed", "description": "client and server" },
        "answer_criteria": "The line that is wrong.", "phase": "refute", "status": "concluded",
        "created_at": "2026-12-06T11:52:05Z", "updated_at": "2026-12-06T12:16:19Z",
        "hypotheses": [{
            "id": "H1", "statement": "It waits.", "kind": "behaviour", "status": "confirmed",
            "updated_at": "2026-12-06T11:55:08Z"
        }],
        "evidence": [{
            "id": "E1", "kind": "code", "summary": "A lock.", "hypotheses": ["H1"], "stance": "supports",
            "by": "mapper-client", "at": "2026-12-06T11:53:09Z"
        }],
        "model": [{ "title": "Flow", "body": "First this." }],
        "log": [{ "at": "2026-12-06T11:52:05Z", "text": "started" }]
    });
    let bench = Bench::new();
    let file = ".rusty/investigations/20261206-login/case.json";
    put(bench.folder(), file, old.to_string());
    let steps = json!({ "case": "20261206-login", "steps": [claim("structure")] });
    bench.call(steps).await;

    let saved = bench.saved("20261206-login");
    for same in [
        "target",
        "answer_criteria",
        "model",
        "log",
        "evidence",
        "created_at",
    ] {
        assert_eq!(saved[same], old[same], "{same}");
    }
    assert_eq!(saved["hypotheses"][0], old["hypotheses"][0]);
    assert_eq!(saved["hypotheses"][1]["id"], "H2");
}

/// The app's page reads a case with the old core, which fails when one of these is missing or has another value.
#[tokio::test]
async fn a_new_case_has_everything_the_old_core_reads() {
    let bench = Bench::new();
    let steps = [claim("behaviour"), decides("command", "supports"), finish()];
    let case = bench.begin(&steps).await;
    let saved = bench.saved(&case);
    assert_eq!(
        saved["target"],
        json!({ "kind": "source", "description": "this project" })
    );
    assert_eq!(
        (&saved["phase"], &saved["status"]),
        (&json!("model"), &json!("concluded"))
    );
    assert_eq!(saved["conclusion"], "The lock is never freed.");
    let claim = &saved["hypotheses"][0];
    assert_eq!(
        (&claim["kind"], &claim["status"]),
        (&json!("behaviour"), &json!("confirmed"))
    );
    let evidence = &saved["evidence"][0];
    assert_eq!(
        (&evidence["stance"], &evidence["by"]),
        (&json!("supports"), &json!("lead"))
    );
    for time in [&saved["created_at"], &claim["updated_at"], &evidence["at"]] {
        assert!(
            time.as_str().is_some_and(|time| time.ends_with('Z')),
            "{time}"
        );
    }
}
