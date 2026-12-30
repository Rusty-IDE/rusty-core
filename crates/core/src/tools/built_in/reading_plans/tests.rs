//! Reading plans.

use std::{fs, sync::Arc};

use serde_json::{json, Value};

use super::ReadPlan;
use crate::{
    protocol::{CallId, Tool, ToolCall, ToolName, ToolOutcome},
    test_support::{new_folder, run_scope},
    tools::Typed,
};

async fn read(plan: &str, find: &str) -> Result<String, String> {
    let folder = new_folder();
    fs::write(folder.path().join("plan.json"), plan).expect("it is writable");
    let call = ToolCall {
        call: CallId("1".into()),
        tool: ToolName("read_plan".into()),
        arguments: json!({ "path": "plan.json", "find": find }),
    };
    let tool = Typed::new(ReadPlan::new(Arc::from(folder.path())));
    match tool.run(call, &run_scope()).await {
        ToolOutcome::Done { text, .. } => Ok(text),
        ToolOutcome::Failed { text, .. } => Err(text),
        other @ ToolOutcome::Stopped { .. } => panic!("{other:?}"),
    }
}

fn plan() -> Value {
    json!({
        "format_version": "1.2",
        "terraform_version": "1.9.2",
        "resource_changes": [
            { "address": "aws_vpc.new", "type": "aws_vpc", "change": {
                "actions": ["create"], "before": null, "after": { "cidr": "10.0.0.0/16", "admin_token": "t0k" },
                "after_unknown": { "id": true }, "after_sensitive": {} } },
            { "address": "aws_db_instance.main", "type": "aws_db_instance", "change": {
                "actions": ["delete", "create"],
                "before": { "name": "a", "engine": "13", "login": "old-s3cret", "tags": { "a": "1", "b": "2" } },
                "after": { "name": "a", "engine": "16", "login": "new-s3cret", "tags": { "a": "1", "b": "3" } },
                "after_unknown": { "address": true },
                "before_sensitive": { "login": true }, "after_sensitive": { "login": true },
                "replace_paths": [["engine"]] } },
            { "address": "module.old.aws_s3_bucket.logs[0]", "type": "aws_s3_bucket",
              "action_reason": "delete_because_no_module",
              "change": { "actions": ["delete"], "before": { "bucket": "logs" }, "after": null } },
            { "address": "aws_iam_role.a", "previous_address": "aws_iam_role.b", "type": "aws_iam_role",
              "change": { "actions": ["no-op"], "before": {}, "after": {} } },
            { "address": "aws_instance.web", "type": "aws_instance", "change": {
                "actions": ["update"],
                "before": { "disks": [{ "size": 1 }, { "size": 2 }], "env": [{ "db_password": "pw1" }] },
                "after": { "disks": [{ "size": 1 }, { "size": 5 }], "env": [{ "db_password": "pw1" }, { "x": 1 }] } } },
            { "address": "aws_vpc.same", "type": "aws_vpc", "change": { "actions": ["no-op"] } },
            { "address": "data.aws_ami.a", "type": "aws_ami", "change": { "actions": ["read"] } }
        ],
        "output_changes": {
            "url": { "actions": ["update"], "before": "a", "after": "b" },
            "same": { "actions": ["no-op"] }
        },
        "resource_drift": [
            { "address": "aws_security_group.web", "type": "aws_security_group", "change": {
                "actions": ["update"], "before": { "open": false }, "after": { "open": true } } }
        ]
    })
}

#[tokio::test]
async fn what_is_lost_comes_first_with_its_cause() {
    let text = read(&plan().to_string(), "").await.expect("it is a plan");
    let expected = "The plan (version 1.9.2) would destroy 1, replace 1, change 1, create 1, move or import 1.

Destroys:
- module.old.aws_s3_bucket.logs[0] (CAREFUL, it may hold data; its module is not in the code any more)

Destroys and makes again:
- aws_db_instance.main (CAREFUL, it may hold data)
  engine: \"13\" -> \"16\"  <- this is why
  address: nothing -> (known after apply)
  login: (secret) -> (secret)
  tags.b: \"2\" -> \"3\"

Changes:
- aws_instance.web
  disks.1.size: 2 -> 5
  env: (secret) -> (secret)

Creates:
- aws_vpc.new

Only moves or imports:
- aws_iam_role.a (was aws_iam_role.b)

Changed or removed by somebody else since the last apply:
- aws_security_group.web
  open: false -> true

Outputs that change:
- url

[The file of the plan holds its secrets. Delete it when you do not need it any more.]";
    assert_eq!(text, expected);
}

#[tokio::test]
async fn one_resource_can_be_seen_with_everything_except_secrets() {
    let plan = plan().to_string();
    let text = read(&plan, "aws_vpc.new").await.expect("it is a plan");
    assert!(text.contains("cidr: nothing -> \"10.0.0.0/16\""), "{text}");
    assert!(text.contains("admin_token: nothing -> (secret)"), "{text}");
    assert!(
        !text.contains("aws_db_instance") && !text.contains("t0k"),
        "{text}"
    );
    let text = read(&plan, "azure").await.expect("it is a plan");
    assert!(text.contains("No step is about \"azure\"."), "{text}");
}

#[tokio::test]
async fn long_plans_are_cut_and_empty_or_broken_ones_say_so() {
    let step = |number| json!({ "address": format!("a.b{number}"), "type": "a", "change": { "actions": ["create"] } });
    let steps: Vec<_> = (0..50).map(step).collect();
    let many = json!({ "format_version": "1.2", "errored": true, "resource_changes": steps });
    let text = read(&many.to_string(), "").await.expect("it is a plan");
    assert!(text.contains("- and 10 more. Use find"), "{text}");
    assert!(text.contains("It ended with an error"), "{text}");
    let text = read("{\"format_version\":\"1.2\"}", "").await;
    assert!(text
        .expect("it is a plan")
        .contains("would change no resource"));
    for other in ["Plan: 1 to add", "{\"@level\":\"info\"}\n{}"] {
        let problem = read(other, "").await.expect_err("it is no plan");
        assert!(problem.contains("terraform show -json"), "{problem}");
    }
}
