use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{json, Value};
use tokio::time::Instant;

use super::mine;
use crate::{
    models::{Copilot, Integration, LoginError, LoginStep, WireFailure},
    protocol::{CredentialError, ModelError},
    test_support::{
        fake_provider::{locked, status, FakeCredentials, FakeProvider, ReadOnly},
        Watch,
    },
};

type Answers = Vec<Result<Value, WireFailure>>;

struct Bench {
    credentials: Arc<FakeCredentials>,
    provider: Arc<FakeProvider>,
    shown: Mutex<Vec<LoginStep>>,
    copilot: Copilot,
}

fn bench(host: &str, answers: Answers) -> Bench {
    let credentials = Arc::new(FakeCredentials::holding("\"before\""));
    let provider = Arc::new(FakeProvider::giving(answers));
    let clock = Watch::database().1;
    let copilot = Copilot::new(host, "app", provider.clone(), credentials.clone(), clock);
    Bench {
        credentials,
        provider,
        shown: Mutex::default(),
        copilot: copilot.expect("a known address"),
    }
}

impl Bench {
    /// Signs in, and tells how many seconds it took.
    async fn sign_in(&self) -> (Result<String, LoginError>, u64) {
        let began = Instant::now();
        let show = |step| locked(&self.shown).push(step);
        let login = self.copilot.login().expect("it can sign in");
        let account = login.sign_in(&mine(), &show).await;
        (account, began.elapsed().as_secs())
    }

    fn saved(&self) -> Value {
        let saved = locked(&self.credentials.0).clone().expect("a credential");
        serde_json::from_str(&saved).expect("it is JSON")
    }
}

fn code(page: &str) -> Result<Value, WireFailure> {
    Ok(
        json!({ "device_code": "d1", "user_code": "ABCD-1234", "verification_uri": page,
        "interval": 5, "expires_in": 900 }),
    )
}

fn github_code() -> Result<Value, WireFailure> {
    code("https://github.com/login/device")
}

fn says(error: &str) -> Result<Value, WireFailure> {
    Ok(json!({ "error": error }))
}

#[tokio::test(start_paused = true)]
async fn the_user_types_a_code_and_is_signed_in() {
    let tokens = json!({ "access_token": "t1", "refresh_token": "r1", "expires_in": 28_800 });
    let answers = vec![
        code("https://mine.ghe.com/login/device"),
        says("authorization_pending"),
        Ok(json!({ "error": "slow_down", "interval": 20 })),
        says("slow_down"),
        Err(WireFailure::TimedOut),
        Ok(tokens),
        Ok(json!({ "login": "octocat" })),
    ];
    let bench = bench("mine.ghe.com", answers);
    let (account, seconds) = bench.sign_in().await;
    assert_eq!(account.as_deref(), Ok("octocat"));
    assert_eq!(seconds, 8 + 8 + 23 + 28 + 28);
    let shown = locked(&bench.shown)[0].clone();
    assert_eq!(shown.address, "https://mine.ghe.com/login/device");
    assert_eq!(shown.code, "ABCD-1234");
    let saved = json!({ "host": "mine.ghe.com", "account": "octocat", "client_id": "app",
        "access_token": "t1", "refresh_token": "r1", "expires_at": 28_800 });
    assert_eq!(bench.saved(), saved);
    let asked = locked(&bench.provider.exchanged);
    assert_eq!(asked[0], "https://mine.ghe.com/login/device/code");
    assert_eq!(asked[1], "https://mine.ghe.com/login/oauth/access_token");
    let forms = locked(&bench.provider.forms);
    assert_eq!(
        (&*forms[0]["client_id"], &*forms[0]["scope"]),
        ("app", "read:user")
    );
    assert_eq!(
        (&*forms[1]["client_id"], &*forms[1]["device_code"]),
        ("app", "d1")
    );
    assert!(forms[1]["grant_type"].ends_with("device_code"));
    let who = locked(&bench.provider.asked)[0].clone();
    assert_eq!(who.url, "https://api.mine.ghe.com/user");
    assert!(!who
        .headers
        .iter()
        .any(|(name, _)| name == "x-github-api-version"));
    assert_eq!(locked(&bench.provider.signed)[0].1, "Bearer t1");
}

#[tokio::test(start_paused = true)]
async fn a_failed_login_changes_nothing() {
    let provider = |error: ModelError| LoginError::Provider(error);
    let token = || Ok(json!({ "access_token": "t1" }));
    let cases: Vec<(Answers, LoginError)> = vec![
        (
            vec![github_code(), says("access_denied")],
            LoginError::Declined,
        ),
        (
            vec![github_code(), says("expired_token")],
            LoginError::Expired,
        ),
        (
            vec![Err(status(401, ""))],
            provider(ModelError::SignInNeeded),
        ),
        (
            vec![github_code(), Err(status(401, ""))],
            provider(ModelError::SignInNeeded),
        ),
        (
            vec![github_code(), token(), Err(status(401, ""))],
            provider(ModelError::SignInNeeded),
        ),
        (
            vec![github_code(), token(), Ok(json!({}))],
            provider(ModelError::SignInNeeded),
        ),
    ];
    for (answers, expected) in cases {
        let bench = bench("github.com", answers);
        assert_eq!(bench.sign_in().await.0, Err(expected));
        assert_eq!(bench.saved(), "before");
    }
}

#[tokio::test(start_paused = true)]
async fn an_unknown_answer_is_refused_without_repeating_it() {
    let secret = || Ok(json!({ "secret": "hunter2" }));
    for answers in [
        vec![secret()],
        vec![github_code(), secret()],
        vec![code("https://github.com.evil.com/")],
    ] {
        let bench = bench("github.com", answers);
        let failed = bench.sign_in().await.0.expect_err("it is refused");
        assert!(matches!(
            &failed,
            LoginError::Provider(ModelError::BadReply(_))
        ));
        assert!(!failed.to_string().contains("hunter2"));
    }
}

#[tokio::test(start_paused = true)]
async fn it_ends_when_the_user_does_nothing() {
    let mut answers = vec![github_code()];
    answers.extend((0..200).map(|_| says("authorization_pending")));
    let bench = bench("github.com", answers);
    assert_eq!(bench.sign_in().await, (Err(LoginError::Expired), 900));
}

#[tokio::test(start_paused = true)]
async fn dropping_it_cancels_it() {
    let bench = bench("github.com", vec![github_code()]);
    let stopped = tokio::time::timeout(Duration::from_secs(2), bench.sign_in()).await;
    assert!(stopped.is_err());
    assert_eq!(
        (locked(&bench.shown).len(), bench.saved()),
        (1, json!("before"))
    );
}

#[tokio::test(start_paused = true)]
async fn an_account_that_cannot_be_saved_is_told() {
    let answers = vec![
        github_code(),
        Ok(json!({ "access_token": "t1" })),
        Ok(json!({ "login": "octocat" })),
    ];
    let mut bench = bench("github.com", answers);
    let full = CredentialError::Unavailable("full".into());
    let store = Arc::new(ReadOnly(FakeCredentials::holding("{}")));
    let clock = Watch::database().1;
    let copilot = Copilot::new("github.com", "app", bench.provider.clone(), store, clock);
    bench.copilot = copilot.expect("a known address");
    assert_eq!(bench.sign_in().await.0, Err(LoginError::NotSaved(full)));
}

#[tokio::test]
async fn it_knows_who_is_signed_in_to_this_github() {
    let saved = |host: &str| json!({ "host": host, "account": "octocat" }).to_string();
    let cases = [
        (Ok(saved("github.com")), Some("octocat")),
        (Ok(saved("mine.ghe.com")), None),
        (Ok("not JSON".into()), None),
        (Err(CredentialError::Missing(mine())), None),
    ];
    for (saved, expected) in cases {
        let bench = bench("github.com", vec![]);
        *locked(&bench.credentials.0) = saved;
        let login = bench.copilot.login().expect("it can sign in");
        let account = login.account(&mine()).await.expect("it can be read");
        assert_eq!(account.as_deref(), expected);
    }
}
