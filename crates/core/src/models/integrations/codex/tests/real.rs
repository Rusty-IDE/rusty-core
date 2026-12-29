//! Asks the real Codex, with the sign-in on this computer. Run it by hand after a change, or when Codex stops working:
//! `cargo test -p rusty-core --lib real_codex -- --ignored --nocapture`. It uses a little of the subscription.

use std::{env, fs, sync::Arc};

use serde_json::json;

use super::{super::Codex, mine};
use crate::{
    models::{
        formats::tests::{input, user},
        Http, Integration,
    },
    protocol::{
        Effort, Entry, HistoryItem, IntegrationName, Model, ModelError, ModelInput, ModelName,
        ProviderData, Reply, ReplyFormat, ReplyPart, StopReason, Tokens, ToolOutcome,
    },
    test_support::{
        built_in_specs::built_in_specs, fake_provider::FakeCredentials, new_folder, run_scope,
        Watch,
    },
    tools::LocalCommands,
};

const MODEL: &str = "gpt-6-luna";

/// The clock stands still in 1970, so no token ever looks old and the sign-in is never renewed from here.
fn codex() -> Codex {
    let home = env::var("HOME").expect("a home folder");
    let saved = fs::read_to_string(format!("{home}/.codex/auth.json")).expect("a sign-in");
    let credentials = Arc::new(FakeCredentials::holding(&saved));
    let http = Arc::new(Http::new().expect("encryption works"));
    Codex::new(http, credentials, Watch::database().1)
}

async fn ask(model: &Arc<dyn Model>, input: &ModelInput) -> Reply {
    let reply = model.reply(input, &run_scope()).await.expect("a reply");
    println!("{:?} {:?} {:?}", reply.stop, reply.usage, reply.text());
    reply
}

fn said(reply: &Reply) -> HistoryItem {
    HistoryItem::Entry(Entry::Reply(reply.clone()))
}

fn model(name: &str) -> Arc<dyn Model> {
    let codex = codex();
    let info = codex.unlisted(&ModelName(name.into()));
    codex.model(info, mine()).expect("it can be made")
}

#[tokio::test]
#[ignore = "uses the real subscription"]
async fn real_codex_tells_its_models_and_quota() {
    let codex = codex();
    let list = codex.list_models(&mine()).await.expect("a list");
    for model in &list.models {
        println!(
            "{} {:?} {:?}",
            model.name.0, model.context_window, model.efforts
        );
    }
    assert!(list.models.iter().any(|model| model.name.0 == MODEL));
    let quota = codex.quota().expect("it tells").quota(&mine()).await;
    let quota = quota.expect("a quota");
    println!("{:?}", quota.limits);
    assert!(!quota.limits.is_empty());
}

#[tokio::test]
#[ignore = "uses the real subscription"]
async fn real_codex_calls_our_tools_and_gets_its_thinking_back() {
    let folder = new_folder();
    let commands = LocalCommands::new(folder.path().into(), None);
    let ask_for = "Find the smallest positive integer n with n mod 7 = 3, n mod 11 = 5 and n mod 13 = 9. \
                   Then read the file src/n.rs, where n is that number, with read_file, and tell me the number in it.";
    let mut input = input(vec![user(ask_for)]);
    input.tools = built_in_specs(Some(Arc::new(commands))).await;
    input.settings.effort = Some(Effort::High);
    let model = model(MODEL);
    let first = ask(&model, &input).await;
    assert_eq!(first.stop, StopReason::ToolCalls);
    assert!(first.keep.is_some(), "no hidden thinking arrived");
    let shown = |part: &ReplyPart| matches!(part, ReplyPart::Thinking(_));
    assert!(first.parts.iter().any(shown), "no thinking was shown");
    input.history.push(said(&first));
    for call in first.tool_calls() {
        println!("{} {:?}", call.name, call.arguments);
        let outcome = ToolOutcome::Done {
            text: "1 | const N: u32 = 4711;".into(),
            facts: vec![],
        };
        let call = call.call;
        input
            .history
            .push(HistoryItem::Entry(Entry::ToolResult { call, outcome }));
    }
    let second = ask(&model, &input).await;
    assert!(second.text().contains("4711"));
}

#[tokio::test]
#[ignore = "uses the real subscription"]
async fn real_codex_answers_in_json_and_obeys_the_limit() {
    let mut input = input(vec![user("Is the sky blue? Say why.")]);
    input.settings.effort = Some(Effort::Low);
    input.settings.format = ReplyFormat::Json {
        name: "answer".into(),
        schema: json!({ "type": "object", "properties": {
            "yes": { "type": "boolean" }, "why": { "type": "string" } }, "required": ["yes"] }),
    };
    let reply = ask(&model(MODEL), &input).await;
    let answer: serde_json::Value = serde_json::from_str(&reply.text()).expect("it is JSON");
    assert_eq!(answer["yes"], true);
    input.settings.max_output = Some(Tokens(5));
    let cut_off = ask(&model(MODEL), &input).await;
    assert_eq!(cut_off.stop, StopReason::OutputLimit);
}

#[tokio::test]
#[ignore = "uses the real subscription"]
async fn real_codex_refuses_in_ways_we_know() {
    let missing = model("gpt-that-is-missing");
    let error = missing.reply(&input(vec![user("Hi")]), &run_scope()).await;
    let error = error.expect_err("there is no such model");
    println!("{error}");
    assert!(matches!(error, ModelError::ModelNotAvailable(_)));
    // Thinking that was not made by this account: the request is sent again without it.
    let mut input = input(vec![user("Say hi.")]);
    input.settings.effort = Some(Effort::Low);
    let mut reply = ask(&model(MODEL), &input).await;
    reply.keep = Some(ProviderData {
        integration: IntegrationName("codex".into()),
        data: json!({ "model": MODEL, "thinking": [{ "after_calls": 0, "encrypted": "bad" }] }),
    });
    input.history.extend([said(&reply), user("Say it again.")]);
    ask(&model(MODEL), &input).await;
}
