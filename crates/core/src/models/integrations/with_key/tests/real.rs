//! Asks the real providers. Run it by hand when something changed or stopped working. Each costs less than a few cents.
//! `cargo test -p rusty-core --lib real_openrouter -- --ignored --nocapture`, with the key in `OPENROUTER_API_KEY`.
//! The same with `real_deepseek` and `DEEPSEEK_API_KEY`, and with `real_qwen` and `DASHSCOPE_API_KEY`.
//!
//! There is none for the subscriptions of Alibaba, because their rules forbid scripts.

use std::{env, sync::Arc};

use super::{mine, KeyProvider, QwenRegion};
use crate::{
    models::{
        formats::tests::{input, user},
        Http, Integration,
    },
    protocol::{Effort, Entry, HistoryItem, ModelInfo, ModelName, StopReason, Tokens, ToolOutcome},
    test_support::{
        built_in_specs::built_in_specs, fake_provider::FakeCredentials, new_folder, run_scope,
    },
    tools::LocalCommands,
};

/// One for each way to think: signed blocks, hidden signatures, encrypted and open text.
const MODELS: [&str; 4] = [
    "anthropic/claude-haiku-5.5",
    "google/gemini-3.1-flash-lite",
    "openai/gpt-6-luna",
    "deepseek/deepseek-v4.1-flash",
];

/// Lets the model call a tool, gives the result back and expects it to be read.
async fn call_a_tool(provider: &KeyProvider, info: ModelInfo) -> Result<(), String> {
    println!("{} {:?}", info.name.0, info.efforts);
    let folder = new_folder();
    let commands = LocalCommands::new(folder.path().into(), None);
    let ask = "Read the file src/n.rs with read_file and tell me the number in it.";
    let mut input = input(vec![user(ask)]);
    input.tools = built_in_specs(Some(Arc::new(commands))).await;
    input.settings.effort = Some(Effort::Low);
    input.settings.max_output = Some(Tokens(4_000));
    let model = provider.model(info, mine()).expect("it can be made");
    let first = model.reply(&input, &run_scope()).await;
    let first = first.map_err(|error| error.to_string())?;
    println!("{:?} keeps thinking: {}", first.usage, first.keep.is_some());
    if first.stop != StopReason::ToolCalls {
        return Err(format!("it called no tool: {}", first.text()));
    }
    let calls = first.tool_calls();
    input.history.push(HistoryItem::Entry(Entry::Reply(first)));
    for call in calls {
        let outcome = ToolOutcome::Done {
            text: "1 | const N: u32 = 4711;".into(),
            facts: vec![],
        };
        let call = call.call;
        let result = Entry::ToolResult { call, outcome };
        input.history.push(HistoryItem::Entry(result));
    }
    let second = model.reply(&input, &run_scope()).await;
    let second = second.map_err(|error| error.to_string())?;
    println!("{:?} {}", second.usage, second.text());
    let read = second.text().contains("4711");
    read.then_some(())
        .ok_or("it did not read the result".into())
}

#[tokio::test]
#[ignore = "needs a key, and costs a little"]
async fn real_openrouter_works_with_every_kind_of_thinking() {
    let key = env::var("OPENROUTER_API_KEY").expect("a key in OPENROUTER_API_KEY");
    let http = Arc::new(Http::new().expect("encryption works"));
    let provider = KeyProvider::openrouter(http, Arc::new(FakeCredentials::holding(&key)));
    all_call_a_tool(&provider, &MODELS).await;
}

#[tokio::test]
#[ignore = "needs a key, and costs a little"]
async fn real_deepseek_works() {
    let key = env::var("DEEPSEEK_API_KEY").expect("a key in DEEPSEEK_API_KEY");
    let http = Arc::new(Http::new().expect("encryption works"));
    let provider = KeyProvider::deepseek(http, Arc::new(FakeCredentials::holding(&key)));
    all_call_a_tool(&provider, &["deepseek-flash", "deepseek-v4-pro"]).await;
}

/// With a key of Singapore that is paid by use.
#[tokio::test]
#[ignore = "needs a key, and costs a little"]
async fn real_qwen_works() {
    let key = env::var("DASHSCOPE_API_KEY").expect("a key in DASHSCOPE_API_KEY");
    let http = Arc::new(Http::new().expect("encryption works"));
    let keys = Arc::new(FakeCredentials::holding(&key));
    let provider = KeyProvider::qwen(QwenRegion::Singapore, http, keys);
    all_call_a_tool(&provider, &["qwen3.8-flash", "qwen3.7-plus"]).await;
}

async fn all_call_a_tool(provider: &KeyProvider, models: &[&str]) {
    let listed = provider.list_models(&mine()).await.expect("a list").models;
    println!("{} models", listed.len());
    let mut failed = vec![];
    for name in models.iter().copied() {
        let info = listed.iter().find(|model| model.name.0 == name).cloned();
        let info = info.unwrap_or_else(|| provider.unlisted(&ModelName(name.into())));
        if let Err(why) = call_a_tool(provider, info).await {
            failed.push((name, why));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
