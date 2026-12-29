//! Asks the real Copilot. Run it by hand when something changed or stopped working. It prints a code; type it on the page it
//! names. It then uses a little of the subscription, and keeps no sign-in.
//! `COPILOT_CLIENT=<id> cargo test -p rusty-core --lib real_copilot -- --ignored --nocapture`, with the public id from the
//! file `src-tauri/copilot-oauth.json` of the IDE.

use std::{env, sync::Arc};

use super::{
    super::{headers, Copilot},
    mine,
};
use crate::{
    models::{
        formats::tests::{input, user},
        Http, Integration, LoginStep,
    },
    protocol::{Effort, Entry, HistoryItem, ModelInfo, StopReason, Tokens, ToolOutcome},
    test_support::{
        built_in_specs::built_in_specs, fake_provider::FakeCredentials, new_folder, run_scope,
        Watch,
    },
    tools::LocalCommands,
};

/// Signs in with the user. The clock stands still in 1970, so the sign-in is never renewed from here.
async fn signed_in() -> Copilot {
    let client = env::var("COPILOT_CLIENT").expect("the public id of the app");
    let credentials = Arc::new(FakeCredentials::holding(""));
    let http = Arc::new(Http::new().expect("encryption works"));
    let clock = Watch::database().1;
    let copilot = Copilot::new("github.com", &client, http, credentials, clock);
    let copilot = copilot.expect("a known address");
    let login = copilot.login().expect("it can sign in");
    let show = |step: LoginStep| println!("open {} and type {}", step.address, step.code);
    login.sign_in(&mine(), &show).await.expect("signed in");
    copilot
}

/// Lets the model call a tool, gives the result back and expects it to be read.
async fn call_a_tool(copilot: &Copilot, info: ModelInfo) -> Result<(), String> {
    println!("{} {:?}", info.name.0, info.route);
    let folder = new_folder();
    let commands = LocalCommands::new(folder.path().into(), None);
    let ask = "Read the file src/n.rs with read_file and tell me the number in it.";
    let mut input = input(vec![user(ask)]);
    input.tools = built_in_specs(Some(Arc::new(commands))).await;
    input.settings.effort = Some(Effort::Low);
    input.settings.max_output = Some(Tokens(8_000));
    let model = copilot.model(info, mine()).expect("it can be made");
    let first = model
        .reply(&input, &run_scope())
        .await
        .map_err(|error| error.to_string())?;
    println!("{:?} {:?}", first.usage, first.keep.is_some());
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
    let second = model
        .reply(&input, &run_scope())
        .await
        .map_err(|error| error.to_string())?;
    println!("{:?} {}", second.usage, second.text());
    let read = second.text().contains("4711");
    read.then_some(())
        .ok_or("it did not read the result".into())
}

#[tokio::test]
#[ignore = "needs the user, and uses the real subscription"]
async fn real_copilot_signs_in_and_works_in_every_format() {
    let copilot = signed_in().await;
    let quota = copilot.quota().expect("it tells").quota(&mine()).await;
    println!("{quota:?}");
    let url = format!("{}/copilot_internal/user", copilot.addresses.account);
    let account = copilot
        .ask(url, headers(), &mine())
        .await
        .expect("an account");
    for (name, value) in account.as_object().expect("an object") {
        // Not the names of people and companies.
        if value.is_boolean() || ["access_type_sku", "copilot_plan"].contains(&name.as_str()) {
            println!("{name}: {value}");
        }
    }
    let mut models = copilot.list_models(&mine()).await.expect("a list").models;
    for model in &models {
        println!("{} {:?} {:?}", model.name.0, model.route, model.efforts);
    }
    models.sort_by(|one, other| one.route.cmp(&other.route));
    models.dedup_by(|one, other| one.route == other.route);
    assert!(!models.is_empty());
    // All of them are tried, so that the user signs in only once.
    let mut failed = vec![];
    for info in models {
        let name = info.name.0.clone();
        if let Err(why) = call_a_tool(&copilot, info).await {
            failed.push((name, why));
        }
    }
    assert!(failed.is_empty() && quota.is_ok(), "{failed:#?}");
}
