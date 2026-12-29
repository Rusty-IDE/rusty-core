use std::sync::Arc;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};

use super::{super::sign_in::CodexTokens, mine};
use crate::{
    models::{SignIn, TokenSignIn, WireFailure},
    protocol::{CredentialError, CredentialName, Credentials, ModelError, Secret},
    test_support::{
        fake_provider::{locked, status, FakeCredentials, FakeProvider, ReadOnly},
        Watch,
    },
};

/// A token that ends this many seconds from now.
fn token(ends: i64, more: Value) -> String {
    let claims = json!({ "exp": ends, "https://api.openai.com/auth": more });
    format!("head.{}.sign", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

struct Bench {
    credentials: Arc<FakeCredentials>,
    provider: Arc<FakeProvider>,
    sign_in: TokenSignIn,
}

fn bench(tokens: &Value, answers: Vec<Result<Value, WireFailure>>) -> Bench {
    let saved = json!({ "tokens": tokens, "auth_mode": "chatgpt" }).to_string();
    let credentials = Arc::new(FakeCredentials::holding(&saved));
    let provider = Arc::new(FakeProvider::giving(answers));
    let clock = Watch::database().1;
    Bench {
        sign_in: TokenSignIn::new(
            Box::new(CodexTokens),
            credentials.clone(),
            provider.clone(),
            clock,
        ),
        credentials,
        provider,
    }
}

impl Bench {
    async fn headers(&self) -> Result<Vec<(String, String)>, ModelError> {
        let headers = self.sign_in.headers(&mine()).await?.headers;
        let shown = headers
            .iter()
            .map(|(name, value)| (name.clone(), value.reveal().to_owned()));
        Ok(shown.collect())
    }

    fn saved(&self) -> Value {
        let saved = locked(&self.credentials.0).clone().expect("a credential");
        serde_json::from_str(&saved).expect("it is JSON")
    }
}

#[tokio::test]
async fn a_good_token_is_used_as_it_is() {
    let access = token(301, json!({ "chatgpt_compute_residency": "eu" }));
    let bench = bench(
        &json!({ "access_token": access, "account_id": "team" }),
        vec![],
    );
    let expected = [
        ("authorization", format!("Bearer {access}")),
        ("chatgpt-account-id", "team".into()),
        ("x-openai-internal-codex-residency", "eu".into()),
    ];
    let expected = expected.map(|(name, value)| (name.to_owned(), value));
    assert_eq!(bench.headers().await.expect("signed"), expected);
}

#[tokio::test]
async fn the_account_can_be_inside_a_token() {
    let id = token(0, json!({ "chatgpt_account_id": "from id" }));
    let access = token(900, json!({ "chatgpt_compute_residency": "no_constraint" }));
    let bench = bench(&json!({ "access_token": access, "id_token": id }), vec![]);
    let headers = bench.headers().await.expect("signed");
    assert_eq!(headers[1].1, "from id");
    assert_eq!(headers.len(), 2);
}

#[tokio::test]
async fn an_old_token_is_renewed_once_and_saved() {
    let new = token(900, json!({}));
    let old = json!({
        "access_token": token(300, json!({})), "refresh_token": "r1", "id_token": "i1", "account_id": "team",
    });
    let bench = bench(
        &old,
        vec![Ok(json!({ "access_token": new, "refresh_token": "r2" }))],
    );
    let (one, two) = tokio::join!(bench.headers(), bench.headers());
    assert_eq!(one.expect("signed")[0].1, format!("Bearer {new}"));
    assert!(two.is_ok());
    let forms = locked(&bench.provider.forms);
    assert_eq!(forms.len(), 1);
    assert_eq!(
        (&*forms[0]["refresh_token"], &*forms[0]["grant_type"]),
        ("r1", "refresh_token")
    );
    let saved = bench.saved();
    let tokens = json!({ "access_token": new, "refresh_token": "r2", "id_token": "i1", "account_id": "team" });
    assert_eq!(saved["tokens"], tokens);
    assert_eq!(saved["auth_mode"], "chatgpt");
    assert_eq!(saved["last_refresh"], "1970-01-01T00:00:00+00:00");
}

#[tokio::test]
async fn a_failed_renewal_keeps_what_was_saved() {
    let old =
        json!({ "access_token": token(0, json!({})), "refresh_token": "r1", "account_id": "a" });
    let needs_user = ModelError::SignInNeeded;
    for (answer, error) in [
        (Err(status(400, "")), Some(needs_user.clone())),
        (Ok(json!({})), Some(needs_user)),
        (
            Err(status(429, "")),
            Some(ModelError::RateLimited { retry_after: None }),
        ),
        (Err(status(500, "")), None),
    ] {
        let bench = bench(&old, vec![answer]);
        let failed = bench.headers().await.expect_err("it is refused");
        match error {
            Some(error) => assert_eq!(failed, error),
            None => assert!(matches!(failed, ModelError::Temporary(_))),
        }
        assert_eq!(bench.saved()["tokens"], old);
    }
}

/// A sign-in that another program renews after it was read the first time.
struct Shared(FakeCredentials, String);

#[async_trait::async_trait]
impl Credentials for Shared {
    async fn get(&self, name: &CredentialName) -> Result<Secret, CredentialError> {
        let read = self.0.get(name).await;
        *locked(&self.0 .0) = Ok(self.1.clone());
        read
    }

    async fn replace(&self, _: &CredentialName, _: Secret) -> Result<(), CredentialError> {
        unreachable!("nothing new came")
    }
}

#[tokio::test]
async fn what_another_program_renewed_is_used() {
    let saved = |ends, renewal| {
        let access = token(ends, json!({}));
        let tokens = json!({ "access_token": access, "refresh_token": renewal, "account_id": "a" });
        (access, json!({ "tokens": tokens }).to_string())
    };
    let ((_, old), (new, theirs)) = (saved(0, "r1"), saved(900, "r2"));
    let credentials = Arc::new(Shared(FakeCredentials::holding(&old), theirs));
    // The renewal was used already.
    let provider = Arc::new(FakeProvider::giving(vec![Err(status(400, ""))]));
    let clock = Watch::database().1;
    let sign_in = TokenSignIn::new(Box::new(CodexTokens), credentials, provider, clock);
    let headers = sign_in.headers(&mine()).await.expect("signed").headers;
    assert_eq!(headers[0].1.reveal(), format!("Bearer {new}"));
}

#[tokio::test]
async fn a_missing_sign_in_is_told_from_a_locked_store() {
    let bench = bench(&json!({ "access_token": "a" }), vec![]);
    assert_eq!(bench.headers().await, Err(ModelError::SignInNeeded));
    for (error, needs_user) in [
        (CredentialError::Missing(mine()), true),
        (CredentialError::Unavailable("locked".into()), false),
    ] {
        *locked(&bench.credentials.0) = Err(error);
        let failed = bench.headers().await.expect_err("nothing to sign with");
        assert_eq!(failed == ModelError::SignInNeeded, needs_user);
    }
}

#[tokio::test]
async fn a_token_that_cannot_be_saved_is_not_used() {
    let tokens =
        json!({ "access_token": token(0, json!({})), "refresh_token": "r1", "account_id": "a" });
    let saved = json!({ "tokens": tokens }).to_string();
    let credentials = Arc::new(ReadOnly(FakeCredentials::holding(&saved)));
    let new = json!({ "access_token": token(900, json!({})) });
    let provider = Arc::new(FakeProvider::giving(vec![Ok(new)]));
    let sign_in = TokenSignIn::new(
        Box::new(CodexTokens),
        credentials,
        provider,
        Watch::database().1,
    );
    let failed = sign_in.headers(&mine()).await.err();
    assert!(
        matches!(failed, Some(ModelError::Temporary(_))),
        "{failed:?}"
    );
}
