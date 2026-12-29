//! Which calls run and which are refused.

use std::sync::Arc;

use serde_json::json;

use super::fake_tool::{allow, good_arguments, reader, request, FakeTool};
use crate::{
    protocol::{
        Access, CallDecision, CallOrder, Reason, Refusal, Ruling, Tool, ToolArguments, ToolCall,
        ToolName, ToolRule, ToolRunner,
    },
    tools::{Toolbox, ToolboxError, Typed},
};

fn tool(fake: FakeTool) -> Arc<dyn Tool> {
    Arc::new(Typed::new(fake))
}

/// `read_file`, once called `fs.read`, is allowed. `write_file` is refused. `lost` has no rule.
fn toolbox() -> Toolbox {
    let mut read_file = reader("read_file");
    read_file.about.old_names = vec![ToolName("fs.read".into())];
    let tools = vec![
        tool(read_file),
        tool(reader("write_file")),
        tool(reader("lost")),
    ];
    let refused = Ruling::Refused(Reason::new("plan mode does not allow it"));
    let write_file = ToolRule {
        tool: ToolName("write_file".into()),
        ruling: refused,
    };
    Toolbox::new(tools, &[allow("read_file", &[]), write_file]).expect("the names differ")
}

fn accepted(name: &str) -> ToolCall {
    match toolbox().decide(&request(name, good_arguments()), &[]) {
        CallDecision::Run(call) => call,
        CallDecision::Refuse(refusal) => panic!("{refusal:?}"),
    }
}

fn refusal(name: &str, arguments: ToolArguments) -> Refusal {
    match toolbox().decide(&request(name, arguments), &[]) {
        CallDecision::Refuse(refusal) => refusal,
        CallDecision::Run(call) => panic!("{call:?}"),
    }
}

#[test]
fn a_call_runs_under_the_current_name_of_its_tool() {
    for name in ["read_file", "fs.read"] {
        let call = accepted(name);
        assert_eq!(call.tool.0, "read_file");
        assert_eq!(call.arguments, json!({ "path": "a.rs" }));
    }
}

#[test]
fn the_model_sees_only_allowed_tools() {
    let toolbox = toolbox();
    let specs = toolbox.specs(&[]);
    let names: Vec<_> = specs.iter().map(|spec| spec.name.0.as_str()).collect();
    assert_eq!(names, ["read_file"]);
}

#[test]
fn a_tool_that_may_not_be_used_is_refused_with_the_reason() {
    let table = [
        ("missing", "There is no tool \"missing\"."),
        (
            "write_file",
            "The tool \"write_file\" cannot be used: plan mode does not allow it.",
        ),
        (
            "lost",
            "The tool \"lost\" cannot be used: the run has no rule for it.",
        ),
    ];
    for (name, expected) in table {
        assert_eq!(refusal(name, good_arguments()).reason.0, expected);
    }
}

#[test]
fn an_unknown_tool_is_answered_with_the_tools_that_can_be_used() {
    let text = refusal("missing", good_arguments()).text;
    assert!(text.ends_with("You can use: read_file."), "{text}");
}

#[test]
fn malformed_arguments_are_refused_and_never_repaired() {
    let broken = ToolArguments::Broken {
        text: "{".into(),
        problem: "it ends too early".into(),
    };
    let table = [
        (broken, "not valid JSON (it ends too early)"),
        (ToolArguments::Json(json!({})), "missing field `path`"),
        (ToolArguments::Json(json!({ "path": 5 })), "invalid type"),
        (
            ToolArguments::Json(json!({ "path": "a", "from": "5" })),
            "invalid type",
        ),
        (
            ToolArguments::Json(json!({ "path": "a", "form": 5 })),
            "unknown field `form`",
        ),
    ];
    for (arguments, problem) in table {
        let refusal = refusal("read_file", arguments);
        assert!(refusal.reason.0.contains(problem), "{}", refusal.reason.0);
        assert!(
            refusal.text.contains("\"properties\""),
            "shows the right form: {}",
            refusal.text
        );
    }
}

#[test]
fn two_tools_cannot_share_a_name_not_even_an_old_one() {
    let mut other = reader("other");
    other.about.old_names = vec![ToolName("read_file".into())];
    for second in [reader("read_file"), other] {
        let error = Toolbox::new(vec![tool(reader("read_file")), tool(second)], &[]).err();
        assert_eq!(
            error,
            Some(ToolboxError::NameUsedTwice(ToolName("read_file".into())))
        );
    }
}

#[test]
fn only_calls_that_read_files_or_start_agents_run_together() {
    use Access::{Network, ReadFiles, RunCommands, StartAgents};
    let table: [(&[Access], &[Access], CallOrder); 5] = [
        (&[StartAgents], &[], CallOrder::Together),
        (&[ReadFiles], &[], CallOrder::Together),
        (&[ReadFiles], &[RunCommands], CallOrder::Alone),
        (&[ReadFiles, Network], &[], CallOrder::Alone),
        (&[Network], &[], CallOrder::Alone),
    ];
    for (access, extra, expected) in table {
        let mut read_file = reader("read_file");
        read_file.about.access = access.to_vec();
        read_file.about.extra_access = extra.to_vec();
        let toolbox = Toolbox::new(vec![tool(read_file)], &[allow("read_file", &[])]);
        let order = toolbox.expect("one tool").order(&accepted("read_file"));
        assert_eq!(order, expected, "{access:?} {extra:?}");
    }
}

#[test]
#[should_panic(expected = "deny_unknown_fields")]
fn a_tool_that_would_ignore_a_misspelled_option_is_found_in_development() {
    drop(Typed::new(super::running::Careless));
}
