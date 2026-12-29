//! What the model reads when it calls a tool in a wrong way. The first two calls were made by a real, small model.

use serde_json::{json, Value};

use super::support::{call, done, tools};
use crate::{
    protocol::{CallDecision, CallId, ToolArguments, ToolCallRequest, ToolRunner},
    test_support::project,
};

/// What is wrong with a call of `apply_changes`.
fn problems(arguments: Value) -> String {
    let (_folder, files) = project(&[]);
    let request = ToolCallRequest {
        call: CallId("call-1".into()),
        name: "apply_changes".into(),
        arguments: ToolArguments::Json(arguments),
    };
    match tools(&files, None).decide(&request, &[]) {
        CallDecision::Refuse(refusal) => {
            let start = "The arguments of \"apply_changes\" are wrong: ";
            let problems = refusal.reason.0.strip_prefix(start);
            problems.expect("it names the tool").into()
        }
        CallDecision::Run(call) => panic!("it must be refused: {call:?}"),
    }
}

#[test]
fn every_wrong_name_is_told_at_once() {
    let table = [
        (
            json!([{ "content": "text", "path": "a.md" }]),
            "missing field `kind` in changes[0], unknown field `content` in changes[0].",
        ),
        (
            json!([{ "kind": "create", "pth": "a.md", "text": "" }, { "kind": "delete" }]),
            "missing field `path` in changes[0], unknown field `pth` in changes[0], \
             missing field `path` in changes[1].",
        ),
    ];
    for (changes, expected) in table {
        assert_eq!(problems(json!({ "changes": changes })), expected);
    }
    let outside = json!({ "changes": [{ "kind": "delete" }], "chek": "test" });
    assert_eq!(
        problems(outside),
        "missing field `path` in changes[0], unknown field `chek`."
    );
}

#[test]
fn a_wrong_value_is_told_together_with_the_names() {
    let wrong_kind = problems(json!({ "changes": [{ "kind": "add", "file": "a.md" }] }));
    assert!(wrong_kind.contains("unknown variant `add`"), "{wrong_kind}");
    assert!(wrong_kind.contains("missing field `path`"), "{wrong_kind}");
    assert!(wrong_kind.contains("unknown field `file`"), "{wrong_kind}");
    let not_a_list = problems(json!({ "changes": "a.md" }));
    assert!(not_a_list.contains("invalid type"), "{not_a_list}");
}

#[tokio::test]
async fn the_text_of_a_file_can_be_called_content() {
    let (folder, files) = project(&[]);
    let changes = json!([{ "kind": "create", "path": "a.md", "content": "hello\n" }]);
    let tools = tools(&files, None);
    done(call(&tools, "apply_changes", json!({ "changes": changes })).await);
    let written = std::fs::read_to_string(folder.path().join("a.md"));
    assert_eq!(written.expect("it was created"), "hello\n");
}
