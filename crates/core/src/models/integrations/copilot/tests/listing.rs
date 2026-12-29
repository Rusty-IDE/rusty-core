use std::sync::Arc;

use serde_json::{json, Value};

use super::{copilot, mine};
use crate::{
    models::Integration,
    protocol::{Effort, ModelError, ModelName, Timestamp, Tokens},
    test_support::fake_provider::{locked, status, FakeProvider},
};

fn listed(id: &str, supports: &Value, more: &Value) -> Value {
    let limits = json!({ "max_context_window_tokens": 200_000, "max_output_tokens": 64_000 });
    let mut model = json!({ "id": id, "name": id.to_uppercase(),
        "capabilities": { "type": "chat", "limits": limits, "supports": supports } });
    for (name, value) in more.as_object().expect("an object") {
        model[name] = value.clone();
    }
    model
}

fn list() -> Value {
    let none = json!({});
    let endpoints = |all: &[&str]| json!({ "supported_endpoints": all });
    json!({ "data": [
        listed("off", &none, &json!({ "policy": { "state": "disabled" } })),
        listed("hidden", &none, &json!({ "model_picker_enabled": false })),
        { "id": "embedding", "capabilities": { "type": "embeddings" } },
        { "unknown": true },
        listed("claude-new", &json!({ "adaptive_thinking": true, "max_thinking_budget": 9, "reasoning_effort": ["low", "max"] }),
            &endpoints(&["/chat/completions", "/responses", "/v1/messages"])),
        listed("claude-old", &json!({ "max_thinking_budget": 32_000, "parallel_tool_calls": false }),
            &endpoints(&["/v1/messages"])),
        listed("gpt-9", &json!({ "reasoning_effort": ["high"] }), &endpoints(&["/chat/completions", "/responses"])),
        listed("gemini", &json!({ "tool_calls": false }), &json!({ "is_chat_fallback": true, "policy": { "state": "enabled" } })),
    ]})
}

#[tokio::test]
async fn the_shown_models_are_listed_with_their_format() {
    let provider = Arc::new(FakeProvider::giving(vec![Ok(list())]));
    let copilot = copilot("github.com", &provider);
    let found = copilot.list_models(&mine()).await.expect("a list");
    let shown = found.models.iter();
    let shown = shown.map(|model| (&*model.name.0, model.route.as_deref().unwrap_or_default()));
    let expected = [
        ("claude-new", "messages"),
        ("claude-old", "messages with a thinking budget"),
        ("gpt-9", "responses"),
        ("gemini", "chat completions"),
    ];
    assert_eq!(shown.collect::<Vec<_>>(), expected);
    assert_eq!(found.suggested, Some(ModelName("gemini".into())));
    let [new, old, gpt, gemini] = &found.models[..] else {
        panic!("four models");
    };
    assert_eq!(
        (&*new.label, new.context_window, new.max_output),
        ("CLAUDE-NEW", Tokens(200_000), Tokens(64_000))
    );
    assert_eq!(new.efforts, [Effort::Low, Effort::Max]);
    assert_eq!(old.efforts, [Effort::Low, Effort::Medium, Effort::High]);
    assert!(old.can.think && !old.can.use_several_tools && gpt.can.think);
    assert!(!gemini.can.think && gemini.efforts.is_empty() && !gemini.can.use_tools);
    let asked = &locked(&provider.asked)[0];
    assert_eq!(asked.url, "https://api.githubcopilot.com/models");
    let program = (
        "copilot-integration-id".into(),
        "copilot-developer-cli".into(),
    );
    assert!(asked.headers.contains(&program));
    let version = ("x-github-api-version".into(), "2026-06-01".into());
    assert!(asked.headers.contains(&version));
}

#[tokio::test]
async fn the_suggestion_is_the_best_that_is_there() {
    let none = json!({});
    let (plain, first) = (
        listed("plain", &none, &none),
        listed("first", &none, &json!({ "is_chat_default": true })),
    );
    let last = listed("last", &none, &json!({ "is_chat_fallback": true }));
    let answers = vec![
        Ok(json!({ "data": [plain, last, first] })),
        Ok(json!({ "data": [plain] })),
        Ok(json!({ "data": [] })),
        Ok(json!({ "models": [] })),
    ];
    let copilot = copilot("github.com", &Arc::new(FakeProvider::giving(answers)));
    for expected in [Some("first"), Some("plain"), None] {
        let found = copilot.list_models(&mine()).await.expect("a list");
        assert_eq!(found.suggested.map(|name| name.0).as_deref(), expected);
    }
    let unknown = copilot.list_models(&mine()).await;
    assert!(matches!(unknown, Err(ModelError::BadReply(_))));
}

#[tokio::test]
async fn a_model_that_says_little_is_still_offered() {
    let empty = json!({ "type": null, "limits": null, "supports": { "reasoning_effort": null } });
    let little = json!({ "data": [{ "id": "bare" }, { "id": "empty", "capabilities": empty, "is_chat_default": null }] });
    let hidden = json!({ "data": [{ "id": "hidden", "model_picker_enabled": false }] });
    let provider = Arc::new(FakeProvider::giving(vec![Ok(little), Ok(hidden)]));
    let copilot = copilot("github.com", &provider);
    for expected in [&["bare", "empty"][..], &["hidden"]] {
        let found = copilot.list_models(&mine()).await.expect("a list").models;
        let names = found.iter().map(|model| &*model.name.0);
        assert_eq!(names.collect::<Vec<_>>(), expected);
    }
}

#[tokio::test]
async fn an_account_without_copilot_is_told_so() {
    let refused = status(
        403,
        "unauthorized: not authorized to use this Copilot feature\n",
    );
    let provider = Arc::new(FakeProvider::giving(vec![Err(refused)]));
    let answer = copilot("github.com", &provider).list_models(&mine()).await;
    let error = answer.expect_err("refused").to_string();
    assert!(error.contains("no active Copilot subscription"), "{error}");
}

#[test]
fn a_model_that_is_not_listed_is_known_by_its_name() {
    let copilot = copilot("github.com", &Arc::default());
    for (name, format) in [
        ("claude-x", "chat completions"),
        ("gpt-5", "responses"),
        ("gpt-5.4-mini", "responses"),
        ("gpt-10-pro", "responses"),
        ("gpt-5-mini", "chat completions"),
        ("gpt-5-mini-2", "chat completions"),
        ("gpt-4.1", "chat completions"),
        ("gemini-3", "chat completions"),
    ] {
        let info = copilot.unlisted(&ModelName(name.into()));
        assert_eq!(info.route.as_deref(), Some(format), "{name}");
        assert_eq!(info.can.think, format != "chat completions", "{name}");
    }
}

#[tokio::test]
async fn the_quota_shows_every_limit() {
    let snapshots = json!({
        "premium_interactions": { "percent_remaining": 80.5, "unlimited": false },
        "chat": { "percent_remaining": 100.0, "unlimited": true },
        "ai_credits": { "entitlement": 5 },
        "nothing": null,
    });
    let answers = vec![
        Ok(
            json!({ "copilot_plan": "pro", "quota_reset_date_utc": "1970-01-01T00:01:00.000Z", "quota_snapshots": snapshots }),
        ),
        Ok(json!({})),
    ];
    let provider = Arc::new(FakeProvider::giving(answers));
    let copilot = copilot("mine.ghe.com", &provider);
    let source = copilot.quota().expect("it tells");
    let quota = source.quota(&mine()).await.expect("a quota");
    assert_eq!(quota.subscription.as_deref(), Some("pro"));
    let mut limits: Vec<_> = quota
        .limits
        .iter()
        .map(|limit| (&*limit.label, limit.used_percent))
        .collect();
    limits.sort_by_key(|limit| limit.0);
    assert_eq!(
        limits,
        [("Premium requests", Some(19.5)), ("ai credits", None)]
    );
    assert_eq!(quota.limits[0].resets_at, Timestamp::from_timestamp(60, 0));
    let asked = locked(&provider.asked)[0].clone();
    assert_eq!(asked.url, "https://api.mine.ghe.com/copilot_internal/user");
    assert!(!asked
        .headers
        .iter()
        .any(|(name, _)| name == "x-github-api-version"));
    assert!(source
        .quota(&mine())
        .await
        .expect("a quota")
        .limits
        .is_empty());
}
