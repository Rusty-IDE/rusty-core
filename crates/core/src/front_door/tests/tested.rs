//! A whole run that changes code and does not test it.

use serde_json::json;

use super::support::{bench, request, Turn};
use crate::{
    protocol::{CheckName, RunEvent, RunOutcome},
    run::WORK_TESTED,
};

#[tokio::test]
async fn untested_work_is_sent_back_once_and_then_named() {
    let change = json!({ "kind": "create", "path": "a.js", "text": "let a = 1;\n" });
    let bench = bench(vec![
        Turn::Call("apply_changes", json!({ "changes": [change] })),
        Turn::Say("It works."),
        Turn::Say("It cannot be tested here."),
    ]);
    let name = CheckName(WORK_TESTED.into());
    let recipe = request("write it").finish_checks(vec![name.clone()]);
    let events = bench.run(recipe).await;
    assert!(bench.text("a.js").is_some(), "{events:?}");
    let expected = RunOutcome::Completed {
        not_passed: vec![name],
    };
    assert_eq!(events.last(), Some(&RunEvent::Finished(expected)));
    let inputs = bench.script.inputs.lock().expect("no crash holds it");
    let read = format!("{:?}", inputs[2].history);
    assert!(read.contains("Your work is not tested"), "{read}");
}
