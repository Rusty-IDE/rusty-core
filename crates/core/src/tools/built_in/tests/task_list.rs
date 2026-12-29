//! The agent's task list.

use serde_json::{json, Value};

use crate::{
    protocol::{CallId, Fact, TaskItem, TaskState, Tool, ToolCall, ToolName, ToolOutcome},
    test_support::run_scope,
    tools::{built_in::task_list::TaskList, Typed},
};

async fn set(tasks: Value) -> ToolOutcome {
    let call = ToolCall {
        call: CallId("1".into()),
        tool: ToolName("task_list".into()),
        arguments: json!({ "tasks": tasks }),
    };
    Typed::new(TaskList).run(call, &run_scope()).await
}

#[tokio::test]
async fn the_whole_list_is_set_also_with_the_names_models_know() {
    let outcome = set(json!([
        { "text": " read ", "state": "done" },
        { "content": "write", "state": "in_progress" },
        { "text": "ask", "state": "waiting" },
    ]))
    .await;
    let task = |text: &str, state| TaskItem {
        text: text.into(),
        state,
    };
    let tasks = vec![
        task("read", TaskState::Done),
        task("write", TaskState::Started),
        task("ask", TaskState::Waiting),
    ];
    let expected = ToolOutcome::Done {
        text: "The list is set. 1 of 3 are done.".into(),
        facts: vec![Fact::TasksSet { tasks }],
    };
    assert_eq!(outcome, expected);
}

#[tokio::test]
async fn a_list_that_is_no_plan_is_refused() {
    let one = json!({ "text": "do it", "state": "open" });
    let table = [
        (
            json!([{ "text": " ", "state": "open" }]),
            "Every task needs a text.",
        ),
        (json!(vec![one; 41]), "at most 40 tasks"),
    ];
    for (tasks, expected) in table {
        let ToolOutcome::Failed { text, facts, .. } = set(tasks).await else {
            panic!("{expected}");
        };
        assert!(text.contains(expected), "{text}");
        assert_eq!(facts, []);
    }
}

#[test]
fn lists_saved_earlier_can_be_read() {
    let read = |state: &str| serde_json::from_value::<TaskState>(json!(state)).ok();
    assert_eq!(read("Open"), Some(TaskState::Open));
    assert_eq!(read("Started"), Some(TaskState::Started));
    assert_eq!(read("Done"), Some(TaskState::Done));
    assert_eq!(read("Cancelled"), Some(TaskState::Cancelled));
}
