use std::sync::{Arc, Mutex};

use serde_json::json;

use super::{mine, KeyProvider, OPENROUTER};
use crate::{
    models::{
        formats::tests::{input, user},
        Integration, WireFailure,
    },
    protocol::{CredentialError, Model, ModelError, ModelName, Tokens},
    test_support::{
        fake_provider::{status, FakeCredentials, FakeProvider, Recorded},
        run_scope,
    },
};

async fn failed(answer: Result<Recorded, WireFailure>) -> ModelError {
    let provider = OPENROUTER(Arc::new(FakeProvider::answering(vec![answer])));
    let info = provider.unlisted(&ModelName("x".into()));
    let model: Arc<dyn Model> = provider.model(info, mine()).expect("it can be made");
    let reply = model.reply(&input(vec![user("one")]), &run_scope()).await;
    reply.expect_err("it fails")
}

fn openrouter_error(code: u16, kind: &str, message: &str) -> String {
    json!({ "error": { "code": code, "message": message, "metadata": { "error_type": kind } } })
        .to_string()
}

#[tokio::test]
async fn openrouters_own_errors_are_understood() {
    let full = openrouter_error(
        400,
        "context_length_exceeded",
        "maximum context length is 9000 tokens",
    );
    let limit = Some(Tokens(9000));
    assert_eq!(
        failed(Err(status(400, &full))).await,
        ModelError::WindowFull { limit }
    );
    // Also in the middle of an answer.
    assert_eq!(
        failed(Ok(vec![Ok(full)])).await,
        ModelError::WindowFull { limit }
    );
    let busy = openrouter_error(429, "rate_limit_exceeded", "slow down");
    let retry_after = None;
    assert_eq!(
        failed(Ok(vec![Ok(busy)])).await,
        ModelError::RateLimited { retry_after }
    );
    let broke = failed(Err(status(
        402,
        &openrouter_error(402, "payment_required", "add credits"),
    )))
    .await;
    assert!(matches!(&broke, ModelError::BadRequest(why) if why.text.contains("add credits")));
}

#[tokio::test]
async fn an_answer_that_broke_is_not_a_reply() {
    let piece = json!({ "choices": [{ "delta": { "content": "h" }, "finish_reason": "error" }] });
    assert!(matches!(
        failed(Ok(vec![Ok(piece.to_string())])).await,
        ModelError::Temporary(_)
    ));
}

#[tokio::test]
async fn a_missing_or_empty_key_needs_the_user() {
    let unavailable = CredentialError::Unavailable("locked".into());
    let missing = CredentialError::Missing(mine());
    for (saved, needs_user) in [
        (Err(missing), true),
        (Ok(" \n".into()), true),
        (Err(unavailable), false),
    ] {
        let credentials = Arc::new(FakeCredentials(Mutex::new(saved)));
        let provider = KeyProvider::openrouter(Arc::new(FakeProvider::default()), credentials);
        let error = provider.list_models(&mine()).await.expect_err("no key");
        assert_eq!(error == ModelError::SignInNeeded, needs_user);
    }
}
