//! Providers that change while the core is open.

use std::sync::Arc;

use serde_json::json;

use super::support::{bench, integration, request, Script, Turn};
use crate::{
    models::{Freshness, KeyPlace, KeyProvider, OwnServer, ServerFormat},
    protocol::{CredentialName, IntegrationName, RunOutcome},
    test_support::fake_provider::{FakeCredentials, FakeProvider},
};

#[tokio::test]
async fn an_integration_can_be_replaced_while_the_core_is_open() {
    let bench = bench(vec![]);
    let changed = Script::new(vec![Turn::Say("from the new one")]);
    bench.core.connect(integration(&changed));
    let handle = bench.core.start(request("hi").build()).await;
    let outcome = handle.expect("it is let in").outcome().await;
    assert_eq!(outcome, RunOutcome::Completed { not_passed: vec![] });
}

#[tokio::test]
async fn the_list_of_a_replaced_integration_is_forgotten() {
    let bench = bench(vec![]);
    let (name, key) = (IntegrationName("lab".into()), CredentialName("mine".into()));
    for model in ["old", "new"] {
        let provider = FakeProvider::giving(vec![Ok(json!([{ "id": model }]))]);
        let server = OwnServer {
            address: "http://localhost:1/v1".into(),
            format: ServerFormat::ChatCompletions,
            key: KeyPlace::Nowhere,
            headers: vec![],
            window: None,
            usual_window: None,
            longest_reply: None,
            efforts: vec![],
        };
        let keys = Arc::new(FakeCredentials::holding(""));
        let server = KeyProvider::own_server(&name.0, server, Arc::new(provider), keys);
        bench.core.connect(Arc::new(server));
        let list = bench.core.models(&name, &key, Freshness::Recent).await;
        assert_eq!(list.expect("a list").models[0].name.0, model);
    }
}
