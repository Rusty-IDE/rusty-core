//! The full output stays readable in its chat until the app closes.

use std::sync::Arc;

use serde_json::json;
use uuid::Uuid;

use super::support::{bench_with, printed, Bench};
use crate::{protocol::ConversationId, tools::KeptOutputs};

/// 1,000 numbered lines.
fn long() -> String {
    (1..=1_000).map(|line| format!("line {line}\n")).collect()
}

async fn run_long(outputs: &Arc<KeptOutputs>) -> (Bench, String) {
    let bench = bench_with(Some(printed(&long())), outputs);
    let text = bench.read("run_command", json!({ "program": "x" })).await;
    (bench, text)
}

#[tokio::test]
async fn a_later_run_of_the_chat_still_finds_it_and_another_chat_does_not() {
    let outputs = Arc::default();
    let (first_run, text) = run_long(&outputs).await;
    assert!(text.contains("[750 lines left out]"), "{text}");
    assert!(
        text.ends_with("characters; read_output 1 has all of it]"),
        "{text}"
    );
    drop(first_run);

    let mut later_run = bench_with(None, &outputs);
    let arguments = json!({ "output": 1, "lines": { "from": 400, "to": 401 } });
    let text = later_run.read("read_output", arguments.clone()).await;
    let title = "x has 1000 lines, and 2 of them are asked for:";
    assert_eq!(text, format!("{title}\n400: line 400\n401: line 401"));

    later_run.scope.conversation = ConversationId(Uuid::from_u128(9));
    let text = later_run.read("read_output", arguments).await;
    assert!(text.starts_with("There is no output 1."), "{text}");
}

#[tokio::test]
async fn lines_are_found_by_a_pattern() {
    let (bench, _) = run_long(&Arc::default()).await;
    let table = [
        (json!({ "output": 1, "find": "LINE 99\\d$" }), 10, "990: "),
        (
            json!({ "output": 1, "find": "9$", "lines": { "from": 10, "to": 30 } }),
            2,
            "19: ",
        ),
    ];
    for (arguments, count, first) in table {
        let text = bench.read("read_output", arguments).await;
        assert_eq!(text.lines().count(), count + 1, "{text}");
        assert!(text.contains(&format!("\n{first}")), "{text}");
    }
    let arguments = json!({ "output": 1, "find": "(" });
    let text = bench.read("read_output", arguments).await;
    assert!(
        text.starts_with("find is not a regular expression"),
        "{text}"
    );
}

#[tokio::test]
async fn an_answer_has_a_limit_and_says_where_to_go_on() {
    let (bench, _) = run_long(&Arc::default()).await;
    let text = bench.read("read_output", json!({ "output": 1 })).await;
    let end = "\n400: line 400\n[600 more. Go on from line 401, or use find.]";
    assert!(text.ends_with(end), "{text}");

    let wide = "y".repeat(1_999) + "\n";
    let wide = bench_with(Some(printed(&wide.repeat(30))), &Arc::default());
    wide.read("run_command", json!({ "program": "x" })).await;
    let text = wide.read("read_output", json!({ "output": 1 })).await;
    assert!(
        text.ends_with("[15 more. Go on from line 16, or use find.]"),
        "{text}"
    );
}

#[tokio::test]
async fn the_oldest_go_first_when_there_is_no_room() {
    let outputs = Arc::new(KeptOutputs::with_room(20_000));
    for _ in 0..3 {
        run_long(&outputs).await;
    }
    let bench = bench_with(None, &outputs);
    let mut found = Vec::new();
    for number in 1..=3 {
        let text = bench.read("read_output", json!({ "output": number })).await;
        found.push(text.starts_with("x has"));
    }
    assert_eq!(found, [false, true, true]);

    let small = Arc::new(KeptOutputs::with_room(1));
    let (bench, _) = run_long(&small).await;
    let text = bench.read("read_output", json!({ "output": 1 })).await;
    assert!(text.starts_with("x has"), "the newest always stays: {text}");
}

#[tokio::test]
async fn an_output_is_read_for_a_question() {
    let lines = long().replace("line 700\n", "the database is locked\n");
    let bench = bench_with(Some(printed(&lines)), &Arc::default());
    bench.read("run_command", json!({ "program": "x" })).await;
    let arguments = json!({ "output": 1, "request": "why the database fails" });
    let text = bench.read("read_output", arguments).await;
    let title = "From the output of x, about \"why the database fails\":\n";
    assert!(text.starts_with(title), "{text}");
    assert!(text.contains("the database is locked"), "{text}");
    assert!(!text.contains("line 100\n"), "{text}");
}
