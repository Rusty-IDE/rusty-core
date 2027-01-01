mod quota;
mod real;
mod sign_in;

use std::sync::Arc;

use serde_json::json;

use super::Codex;
use crate::{
    models::{Freshness, Integration, ModelCatalog, WireFailure},
    protocol::{CredentialName, Effort, FoundModel, ModelError, ModelName, Timestamp, Tokens},
    test_support::{
        fake_provider::{locked, FakeCredentials, FakeProvider},
        Watch,
    },
};

fn mine() -> CredentialName {
    CredentialName("mine".into())
}

fn codex(provider: &Arc<FakeProvider>) -> Codex {
    let signed_in = r#"{"tokens":{"access_token":"a","account_id":"b"}}"#;
    let credentials = Arc::new(FakeCredentials::holding(signed_in));
    Codex::new(provider.clone(), credentials, Watch::database().1)
}

fn list() -> serde_json::Value {
    let levels = json!([{ "effort": "low" }, { "effort": "xhigh" }, { "effort": "ultra" }]);
    json!({ "models": [
        { "slug": "second", "visibility": "list", "priority": 2, "input_modalities": ["text"] },
        { "slug": "hidden", "visibility": "hide", "priority": 0 },
        { "unknown": true },
        { "slug": "first", "display_name": "First", "visibility": "list", "priority": 1,
          "context_window": 500_000, "max_context_window": 872_000,
          "supported_reasoning_levels": levels, "supports_parallel_tool_calls": false },
    ]})
}

#[tokio::test]
async fn the_shown_models_are_listed_with_the_best_first() {
    let provider = Arc::new(FakeProvider::giving(vec![Ok(list())]));
    let found = codex(&provider).list_models(&mine()).await.expect("a list");
    let names: Vec<_> = found
        .models
        .iter()
        .map(|model| model.name.0.as_str())
        .collect();
    assert_eq!(names, ["first", "second"]);
    assert_eq!(found.suggested, Some(ModelName("first".into())));
    let first = &found.models[0];
    assert_eq!(
        (first.label.as_str(), first.context_window),
        ("First", Tokens(872_000))
    );
    assert_eq!(first.efforts, [Effort::Low, Effort::ExtraHigh]);
    assert!(first.can.think && !first.can.use_several_tools);
    let second = &found.models[1];
    assert_eq!(
        (second.label.as_str(), second.context_window),
        ("second", Tokens(272_000))
    );
    assert!(!second.can.think && second.can.use_several_tools);
    assert!(first.can.see_pictures && !second.can.see_pictures);
    let asked = &locked(&provider.asked)[0];
    assert!(asked
        .url
        .starts_with("https://chatgpt.com/backend-api/codex/models?client_version="));
    assert_eq!(asked.body, None);
}

#[tokio::test]
async fn an_unknown_answer_is_not_an_empty_list() {
    let provider = Arc::new(FakeProvider::giving(vec![Ok(json!({ "data": [] }))]));
    let error = codex(&provider).list_models(&mine()).await;
    assert!(matches!(error, Err(ModelError::BadReply(_))));
}

#[tokio::test]
async fn the_quota_has_both_limits() {
    let window = |seconds: u64| json!({ "used_percent": 12.5, "limit_window_seconds": seconds, "reset_at": 60 });
    let limits = json!({ "primary_window": window(18_000), "secondary_window": window(604_800) });
    let answers = vec![
        Ok(json!({ "plan_type": "plus", "rate_limit": limits })),
        Ok(json!({ "rate_limit": { "primary_window": null } })),
    ];
    let codex = codex(&Arc::new(FakeProvider::giving(answers)));
    let source = codex.quota().expect("it tells");
    let quota = source.quota(&mine()).await.expect("a quota");
    assert_eq!(quota.subscription.as_deref(), Some("plus"));
    let labels: Vec<_> = quota
        .limits
        .iter()
        .map(|limit| limit.label.as_str())
        .collect();
    assert_eq!(labels, ["5 hours", "7 days"]);
    assert_eq!(quota.limits[0].used_percent, Some(12.5));
    assert_eq!(quota.limits[0].resets_at, Timestamp::from_timestamp(60, 0));
    assert!(source
        .quota(&mine())
        .await
        .expect("a quota")
        .limits
        .is_empty());
}

#[tokio::test]
async fn the_catalog_asks_again_only_when_it_must() {
    let failed = || Err(WireFailure::TimedOut);
    let answers = vec![Ok(list()), failed(), failed(), Ok(json!({ "models": [] }))];
    let provider = Arc::new(FakeProvider::giving(answers));
    let codex = codex(&provider);
    let clock = Watch::database().1;
    let catalog = ModelCatalog::new(clock.clone());
    let asked = || locked(&provider.asked).len();
    let recent = Freshness::Recent;
    for _ in 0..2 {
        assert_eq!(
            catalog
                .list(&codex, &mine(), recent)
                .await
                .expect("a list")
                .models
                .len(),
            2
        );
    }
    assert_eq!(asked(), 1);
    clock.pass(std::time::Duration::from_secs(300));
    // The provider does not answer, so the old list is used, but not when the user asked for a new one.
    let first = catalog
        .find(&codex, &mine(), &ModelName("first".into()))
        .await;
    assert!(matches!(first, FoundModel::Listed(_)));
    assert!(catalog
        .list(&codex, &mine(), Freshness::AskAgain)
        .await
        .is_err());
    assert_eq!(asked(), 3);
    let first = catalog.list(&codex, &mine(), Freshness::AskAgain).await;
    assert_eq!(first.expect("a new list").models, []);
    let gone = catalog
        .find(&codex, &mine(), &ModelName("first".into()))
        .await;
    assert!(matches!(gone, FoundModel::Assumed(info) if info.label == "first"));
    assert_eq!(asked(), 4);
}
