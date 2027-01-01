//! What the small model does in a run.

use serde_json::json;

use super::support::{bench, named, request, Turn};
use crate::{
    protocol::{Cost, RunEvent, Usage},
    recipe::SmartTools,
};

#[tokio::test]
async fn the_small_model_writes_the_summary() {
    let long: &'static str = Box::leak("word ".repeat(15_000).into_boxed_str());
    let turns = (0..12).map(|_| Turn::Say(long)).collect();
    let bench = bench(turns);
    for _ in 0..6 {
        bench
            .run(request("more").small_model(named("test", "small")))
            .await;
    }
    let asked = bench.script.asked.lock().expect("no crash holds it");
    assert!(asked.contains(&"small".into()), "{asked:?}");
}

#[tokio::test]
async fn what_tools_ask_the_small_model_counts() {
    let search = json!({ "request": "where one is" });
    let bench = bench(vec![
        Turn::Call("search_codebase", search),
        Turn::Say(r#"{ "queries": [{ "pattern": "one" }] }"#),
        Turn::Say("in a.txt"),
    ]);
    let small = named("test", "small");
    let events = bench.run(request("find it").small_model(small)).await;
    let usage = Usage {
        cost: Some(Cost(5)),
        ..Usage::default()
    };
    let asked = events
        .iter()
        .position(|event| {
            matches!(event,
                RunEvent::SmartToolAsked { model, .. } if model == "test/small"
            )
        })
        .expect("the request to the small model was saved");
    let RunEvent::SmartToolAsked { call, .. } = &events[asked] else {
        unreachable!();
    };
    assert!(events[..asked].iter().any(|event| matches!(event,
        RunEvent::ToolDecided { call: decided, .. } if decided == call
    )));
    assert!(events[asked + 1..].iter().any(|event| matches!(event,
        RunEvent::ToolFinished { call: finished, .. } if finished == call
    )));
    assert!(events.contains(&RunEvent::ToolsAskedModel { usage }));
    assert_eq!(bench.saved::<i64>("cost_millionths"), 5);
}

#[tokio::test]
async fn a_tool_that_may_not_ask_the_small_model_looks_for_words() {
    let search = json!({ "request": "where one is" });
    let bench = bench(vec![
        Turn::Call("search_codebase", search),
        Turn::Say("in a.txt"),
    ]);
    let not_searching = SmartTools {
        searching: false,
        ..SmartTools::default()
    };
    let request = request("find it").small_model(named("test", "small"));
    let events = bench.run(request.smart_tools(not_searching)).await;
    assert!(!events
        .iter()
        .any(|event| matches!(event, RunEvent::SmartToolAsked { .. })));
    let asked = bench.script.asked.lock().expect("no crash holds it");
    assert!(!asked.contains(&"small".into()), "{asked:?}");
}
