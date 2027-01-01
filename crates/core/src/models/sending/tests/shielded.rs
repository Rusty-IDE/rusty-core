use std::sync::Arc;

use serde_json::json;

use super::super::secrets::{all_patterns_work, hide, hide_in};
use crate::{
    models::{
        formats::tests::{input, photo, thoughtful_reply, user},
        Shielded,
    },
    protocol::{
        CallId, Entry, HistoryItem, LiveEvent, Model, ModelError, SecretPolicy, ToolOutcome,
    },
    test_support::{fake_model::says, watched_run_scope},
};

#[test]
fn known_secrets_are_hidden() {
    assert!(all_patterns_work());
    // In two pieces, so that no other program takes this file for a leak.
    let key = ["sk-", "abcdefghijklmnop1234"].concat();
    let token = ["eyJhbGci", "OiJIUzI1.eyJzdWIi", "OiIx.SflKxwRJ"].concat();
    for (text, hidden) in [
        (format!("use {key} now"), "use [REDACTED] now"),
        (format!("({token})"), "([REDACTED])"),
        (
            "Authorization: Bearer abc.def-123".into(),
            "Authorization: Bearer [REDACTED]",
        ),
        (
            "postgres://me:hunter2hunter@host/db".into(),
            "postgres://me:[REDACTED]@host/db",
        ),
        (
            "password=hunter2secret, next".into(),
            "password=[REDACTED], next",
        ),
        (
            r#""apiKey": "a1b2c3d4e5""#.into(),
            r#""apiKey": "[REDACTED]""#,
        ),
    ] {
        assert_eq!(hide(&text).as_deref(), Some(hidden), "{text}");
    }
}

#[test]
fn code_that_only_names_a_secret_stays_as_it_is() {
    for text in [
        "apiKey: draft.apiKey2",
        "token = config.auth.token",
        "const secret = loadSecret();",
        "token: CancellationToken",
        "https://me:${TOKEN_12345}@host",
        "password: 12345678901",
        "the token is too long",
    ] {
        assert_eq!(hide(text), None, "{text}");
    }
}

#[test]
fn every_text_of_a_value_is_searched() {
    let mut value =
        json!({ "a": ["password=hunter2secret", 1], "b": { "c": "password=hunter2secret" } });
    assert_eq!(hide_in(&mut value), 2);
    let hidden = "password=[REDACTED]";
    assert_eq!(value, json!({ "a": [hidden, 1], "b": { "c": hidden } }));
}

const SECRET: &str = "password=hunter2secret";

fn result() -> HistoryItem {
    HistoryItem::Entry(Entry::ToolResult {
        call: CallId("c".into()),
        outcome: ToolOutcome::Done {
            text: SECRET.into(),
            facts: vec![],
        },
    })
}

#[tokio::test]
async fn a_secret_is_hidden_wherever_it_is() {
    let model = says("ok");
    let shielded = Shielded::new(model.clone(), SecretPolicy::Mask);
    let summary = HistoryItem::Summary(SECRET.into());
    let mut input = input(vec![user(SECRET), summary, result(), thoughtful_reply()]);
    input.instructions[0].text = SECRET.into();
    input.changing[0].text = SECRET.into();
    let (scope, mut live) = watched_run_scope();
    shielded.reply(&input, &scope).await.expect("a reply");
    shielded.reply(&input, &scope).await.expect("a reply");
    let sent = &model.inputs()[0];
    let text = format!(
        "{:?}{:?}{:?}",
        sent.instructions,
        sent.changing,
        &sent.history[..3]
    );
    assert!(!text.contains("hunter2"), "{text}");
    assert_eq!(text.matches("[REDACTED]").count(), 5);
    assert_eq!(
        sent.history[3], input.history[3],
        "hidden thinking must not change"
    );
    let events = std::iter::from_fn(|| live.try_recv().ok());
    let warnings = events.filter(|event| matches!(event, LiveEvent::Warning(_)));
    assert_eq!(warnings.count(), 1);
}

#[tokio::test]
async fn the_policy_decides() {
    let input = input(vec![user(SECRET)]);
    for (policy, warned) in [(SecretPolicy::Off, false), (SecretPolicy::Warn, true)] {
        let model = says("ok");
        let (scope, mut live) = watched_run_scope();
        let shielded = Shielded::new(model.clone(), policy);
        shielded.reply(&input, &scope).await.expect("a reply");
        assert_eq!(model.inputs()[0], input);
        assert_eq!(matches!(live.try_recv(), Ok(LiveEvent::Warning(_))), warned);
    }
    let model = says("ok");
    let blocking = Shielded::new(Arc::clone(&model) as Arc<dyn Model>, SecretPolicy::Block);
    let (scope, _live) = watched_run_scope();
    let error = blocking.reply(&input, &scope).await;
    assert!(matches!(error, Err(ModelError::Blocked(_))));
    assert_eq!(model.inputs().len(), 0);
}

#[tokio::test]
async fn an_input_without_secrets_is_sent_as_it_is() {
    let model = says("ok");
    let input = input(vec![user("hello"), thoughtful_reply()]);
    let (scope, _live) = watched_run_scope();
    let shielded = Shielded::new(model.clone(), SecretPolicy::Block);
    shielded.reply(&input, &scope).await.expect("a reply");
    assert_eq!(model.inputs()[0], input);
}

#[tokio::test]
async fn a_picture_stays_when_its_text_had_a_secret() {
    let model = says("ok");
    let (scope, _live) = watched_run_scope();
    let shielded = Shielded::new(model.clone(), SecretPolicy::Mask);
    let input = input(vec![photo("c1", SECRET)]);
    shielded.reply(&input, &scope).await.expect("a reply");
    let sent = &model.inputs()[0].history[0];
    assert_eq!(*sent, photo("c1", "password=[REDACTED]"));
}
