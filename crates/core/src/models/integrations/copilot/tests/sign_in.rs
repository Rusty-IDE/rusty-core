use std::sync::Arc;

use serde_json::{json, Value};

use super::{
    super::{addresses::Addresses, sign_in::CopilotTokens},
    mine,
};
use crate::{
    models::{SignIn, TokenSignIn, WireFailure},
    protocol::ModelError,
    test_support::{
        fake_provider::{locked, status, FakeCredentials, FakeProvider},
        Watch,
    },
};

/// Signs with this credential, and tells which token was used and what is saved after it.
async fn sign(
    saved: &Value,
    answers: Vec<Result<Value, WireFailure>>,
) -> (Result<String, ModelError>, Value, Arc<FakeProvider>) {
    let credentials = Arc::new(FakeCredentials::holding(&saved.to_string()));
    let provider = Arc::new(FakeProvider::giving(answers));
    let addresses = Addresses::of("github.com").expect("a known address");
    let tokens = Box::new(CopilotTokens::new(&addresses));
    let clock = Watch::database().1;
    let sign_in = TokenSignIn::new(tokens, credentials.clone(), provider.clone(), clock);
    let headers = sign_in.headers(&mine()).await;
    let used = headers.map(|signed| signed.headers[0].1.reveal().to_owned());
    let saved = locked(&credentials.0).clone().expect("a credential");
    (
        used,
        serde_json::from_str(&saved).expect("it is JSON"),
        provider,
    )
}

/// The clock of the tests stands at zero.
fn ending(at: i64) -> Value {
    json!({ "host": "github.com", "access_token": "old", "refresh_token": "r1", "client_id": "app", "expires_at": at })
}

#[tokio::test]
async fn a_token_is_renewed_shortly_before_its_end() {
    for saved in [
        ending(301),
        json!({ "host": "github.com", "access_token": "old" }),
    ] {
        let (used, after, _) = sign(&saved, vec![]).await;
        assert_eq!((used, after), (Ok("Bearer old".into()), saved));
    }
    let new = json!({ "access_token": "new", "refresh_token": "r2", "expires_in": 28_800 });
    let (used, after, provider) = sign(&ending(300), vec![Ok(new)]).await;
    assert_eq!(used, Ok("Bearer new".into()));
    let saved = json!({ "host": "github.com", "access_token": "new", "refresh_token": "r2", "client_id": "app", "expires_at": 28_800 });
    assert_eq!(after, saved);
    let form = &locked(&provider.forms)[0];
    let sent = ["grant_type", "refresh_token", "client_id"].map(|field| &*form[field]);
    assert_eq!(sent, ["refresh_token", "r1", "app"]);
}

#[tokio::test]
async fn a_token_that_still_works_is_used_when_no_new_one_comes() {
    // GitHub refuses with a normal status.
    let refused = || Ok(json!({ "error": "bad_refresh_token" }));
    for answer in [Err(status(500, "")), refused()] {
        let (used, after, _) = sign(&ending(1), vec![answer]).await;
        assert_eq!((used, after), (Ok("Bearer old".into()), ending(1)));
    }
    let (used, ..) = sign(&ending(0), vec![refused()]).await;
    assert_eq!(used, Err(ModelError::SignInNeeded));
    let (used, ..) = sign(&ending(0), vec![Err(status(500, ""))]).await;
    assert!(matches!(used, Err(ModelError::Temporary(_))));
}

#[tokio::test]
async fn a_token_is_never_sent_to_another_github() {
    for host in [json!("mine.ghe.com"), json!(null)] {
        let mut saved = ending(0);
        saved["host"] = host;
        let (used, after, provider) = sign(&saved, vec![]).await;
        assert_eq!((used, after), (Err(ModelError::SignInNeeded), saved));
        assert!(locked(&provider.forms).is_empty());
    }
}
