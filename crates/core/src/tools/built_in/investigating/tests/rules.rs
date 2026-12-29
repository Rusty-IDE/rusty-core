//! What the case file does not accept, and what a step changes.

use serde_json::{json, Value};

use super::{claim, decides, finish, seen, text, Bench};
use crate::protocol::{Fact, ToolOutcome};

/// What a claim is after these steps, and its note.
async fn claim_after(about: &str, steps: &[Value]) -> (String, String) {
    let bench = Bench::new();
    let case = bench.begin(&[&[claim(about)], steps].concat()).await;
    let claim = &bench.saved(&case)["hypotheses"][0];
    let word = |name: &str| claim[name].as_str().expect("it is a text").to_owned();
    (word("status"), word("note"))
}

#[tokio::test]
async fn evidence_decides_a_claim_only_when_it_says_so() {
    let table = [
        (vec![], "open"),
        (vec![seen("command", "supports")], "open"),
        (vec![decides("command", "supports")], "confirmed"),
        (vec![decides("command", "refutes")], "refuted"),
        (
            vec![decides("command", "supports"), seen("code", "refutes")],
            "open",
        ),
        // What ran can come before what decides.
        (
            vec![seen("trace", "supports"), decides("code", "supports")],
            "confirmed",
        ),
    ];
    for (steps, expected) in table {
        let (status, _) = claim_after("behaviour", &steps).await;
        assert_eq!(status, expected, "{steps:?}");
    }
}

#[tokio::test]
async fn reading_confirms_how_it_is_built_but_not_what_it_does() {
    let read = decides("code", "supports");
    let (status, _) = claim_after("structure", std::slice::from_ref(&read)).await;
    assert_eq!(status, "confirmed");

    refused(&[claim("behaviour"), read.clone()], "nothing was run yet").await;

    let mut with_reason = read;
    with_reason["cannot_run"] = json!("It needs the server.");
    let (status, note) = claim_after("behaviour", &[with_reason]).await;
    assert_eq!(status, "confirmed");
    assert_eq!(
        note,
        "Wrong if: it ends in a second Nothing was run: It needs the server."
    );
}

/// These steps are refused with this text, and nothing is saved.
async fn refused(steps: &[Value], expected: &str) {
    let bench = Bench::new();
    let case = bench.begin(&[]).await;
    let before = bench.saved(&case);
    let outcome = bench.call(json!({ "case": case, "steps": steps })).await;
    let step = format!("Nothing was saved. Step {}: ", steps.len());
    let ToolOutcome::Failed { text, .. } = &outcome else {
        panic!("{steps:?}");
    };
    assert!(text.starts_with(&step) && text.contains(expected), "{text}");
    assert_eq!(bench.saved(&case), before);
}

#[tokio::test]
async fn a_step_that_does_not_fit_is_refused_and_nothing_is_saved() {
    let mut unknown = seen("command", "supports");
    unknown["claims"] = json!(["H1", "H7"]);
    let mut about_nothing = seen("command", "supports");
    about_nothing["claims"] = json!([]);
    let mut from_nowhere = seen("command", "supports");
    from_nowhere["from"] = json!(" ");
    let mut vague = claim("structure");
    vague["wrong_if"] = json!("");
    let again = json!({ "kind": "open", "title": "a", "question": "b" });
    let table = [
        (unknown, "there is no claim \"H7\". The case has: H1"),
        (about_nothing, "name the claims"),
        (from_nowhere, "from is missing"),
        (decides("command", "context"), "cannot decide"),
        (vague, "wrong_if is missing"),
        (again, "only be the first step"),
        (finish(), "not decided: H1"),
        (json!({ "kind": "pause", "needs": "" }), "needs is missing"),
    ];
    for (step, expected) in table {
        refused(&[claim("structure"), step], expected).await;
    }
    refused(&[finish()], "no evidence yet").await;

    let bench = Bench::new();
    let outcome = bench.call(json!({ "steps": [finish()] })).await;
    assert!(text(&outcome).starts_with("Name the case, or begin a new one"));
}

#[tokio::test]
async fn a_case_can_end_with_a_claim_that_nobody_could_decide() {
    let bench = Bench::new();
    let mut end = finish();
    end["undecided"] = json!([{ "claim": "H1", "why": "It never happened again." }]);
    let case = bench
        .begin(&[claim("behaviour"), seen("command", "supports"), end])
        .await;
    let saved = bench.saved(&case);
    assert_eq!(saved["status"], "concluded");
    assert_eq!(saved["hypotheses"][0]["status"], "dropped");
    let note = saved["hypotheses"][0]["note"].as_str().expect("a text");
    assert!(note.ends_with("Undecided: It never happened again."));
}

#[tokio::test]
async fn a_step_opens_a_closed_case_again() {
    let bench = Bench::new();
    let pause = json!({ "kind": "pause", "needs": "The password." });
    let case = bench.begin(&[pause]).await;
    assert_eq!(bench.saved(&case)["status"], "paused");
    assert_eq!(bench.saved(&case)["pause_reason"], "The password.");

    let steps = json!({ "case": case, "steps": [claim("structure")] });
    let outcome = bench.call(steps).await;
    assert!(matches!(outcome.facts(), [Fact::CaseSaved { .. }]));
    let saved = bench.saved(&case);
    assert_eq!(saved["status"], "open");
    assert_eq!(saved.get("pause_reason"), None);
}
