use std::sync::Arc;

use serde_json::json;

use crate::{
    models::{
        formats::tests::{done, info, input, text, thoughtful_reply},
        integrations::Codex,
        Integration, WireFailure,
    },
    protocol::{CredentialName, LiveEvent, Model, ModelError, ReplyEvent, ReplyPart, StopReason},
    test_support::{
        fake_provider::{locked, status, FakeCredentials, FakeProvider},
        watched_run_scope, Watch,
    },
};

const SIGNED_IN: &str = r#"{"tokens":{"access_token":"a","account_id":"b"}}"#;

fn model(provider: &Arc<FakeProvider>) -> Arc<dyn Model> {
    let credentials = Arc::new(FakeCredentials::holding(SIGNED_IN));
    let codex = Codex::new(provider.clone(), credentials, Watch::database().1);
    let model = codex.model(info(), CredentialName("mine".into()));
    model.expect("it can be made")
}

#[tokio::test]
async fn a_reply_is_shown_while_it_arrives() {
    let provider = Arc::new(FakeProvider::answering(vec![Ok(vec![
        Ok(text("Hel")),
        Ok(text("lo")),
        Ok(done()),
    ])]));
    let (scope, mut live) = watched_run_scope();
    let reply = model(&provider)
        .reply(&input(vec![]), &scope)
        .await
        .expect("a reply");
    assert_eq!(reply.parts, [ReplyPart::Text("Hello".into())]);
    assert_eq!(reply.stop, StopReason::Finished);
    assert_eq!(reply.usage.input.map(|tokens| tokens.0), Some(10));
    let headers = locked(&provider.asked)[0].headers.clone();
    let conversation = input(vec![]).cache_key.0.to_string();
    assert!(
        headers.contains(&("session_id".into(), conversation)),
        "{headers:?}"
    );
    let shown = LiveEvent::Reply(ReplyEvent::Text("Hel".into()));
    assert_eq!(live.try_recv(), Ok(shown));
}

#[tokio::test]
async fn a_stopped_reply_keeps_its_text_but_no_calls() {
    let call = json!({ "type": "response.output_item.done", "item": {
        "type": "function_call", "call_id": "c", "name": "read", "arguments": "{}",
    }});
    let pieces = [
        Ok(text("Hel")),
        Ok(call.to_string()),
        Err(WireFailure::Cancelled),
    ];
    let only_call = pieces[1..].to_vec();
    let answers = vec![Ok(pieces.to_vec()), Ok(only_call)];
    let provider = Arc::new(FakeProvider::answering(answers));
    let model = model(&provider);
    let (scope, _live) = watched_run_scope();
    let reply = model
        .reply(&input(vec![]), &scope)
        .await
        .expect("a part of it");
    assert_eq!(reply.parts, [ReplyPart::Text("Hel".into())]);
    assert_eq!(reply.stop, StopReason::Stopped);
    let nothing = model.reply(&input(vec![]), &scope).await;
    assert_eq!(nothing, Err(ModelError::Cancelled));
}

#[tokio::test]
async fn a_refused_setting_is_changed_once_and_stays_changed() {
    let refused = || {
        Err(status(
            400,
            r#"{"error":{"code":"invalid_encrypted_content"}}"#,
        ))
    };
    let answers = vec![refused(), Ok(vec![Ok(done())]), refused()];
    let provider = Arc::new(FakeProvider::answering(answers));
    let model = model(&provider);
    let (scope, _live) = watched_run_scope();
    let history = || input(vec![thoughtful_reply()]);
    model
        .reply(&history(), &scope)
        .await
        .expect("the second try works");
    let has_thinking = |request| {
        provider
            .body(request)
            .to_string()
            .contains("\"secret thought\"")
    };
    assert_eq!((has_thinking(0), has_thinking(1)), (true, false));
    // Refused again: it is not sent forever.
    let error = model.reply(&history(), &scope).await;
    assert!(matches!(error, Err(ModelError::BadRequest(_))), "{error:?}");
    assert!(!has_thinking(2));
    assert_eq!(locked(&provider.asked).len(), 3);
}

#[tokio::test]
async fn a_lost_connection_is_a_temporary_problem() {
    let lost = Err(WireFailure::Connection("reset".into()));
    let answers = vec![Ok(vec![Ok(text("Hel")), lost]), Ok(vec![Ok(text("Hel"))])];
    let provider = Arc::new(FakeProvider::answering(answers));
    let model = model(&provider);
    let (scope, _live) = watched_run_scope();
    for why in ["the connection failed: reset", "the reply ended early"] {
        match model.reply(&input(vec![]), &scope).await {
            Err(ModelError::Temporary(detail)) => assert_eq!(detail.text, why),
            other => panic!("a temporary problem was expected: {other:?}"),
        }
    }
}
