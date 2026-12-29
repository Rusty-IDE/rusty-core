//! `web_search` and the services.

use std::{
    future::pending,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::support::{call, done, failed};
use crate::{
    models::WireFailure,
    protocol::{
        Clock, CredentialError, CredentialName, RunScope, Timestamp, ToolOutcome, ToolProblem,
    },
    test_support::{
        fake_provider::{status, FakeCredentials, FakeProvider, Recorded},
        run_scope,
    },
    web::{
        searching::{FoundPage, WebSearch},
        Exa, ExaWithoutKey, SearchProblem, SearchService, Tavily, WebQuery, WithKey,
    },
};

struct Noon;

impl Clock for Noon {
    fn now(&self) -> Timestamp {
        "2026-12-28T12:00:00Z".parse().expect("a time")
    }
}

fn account(network: &Arc<FakeProvider>, key: Result<&str, CredentialError>) -> WithKey {
    WithKey {
        network: network.clone(),
        credentials: Arc::new(FakeCredentials(Mutex::new(key.map(Into::into)))),
        key: CredentialName("search".into()),
    }
}

fn tavily(answer: Result<Value, WireFailure>) -> (Arc<FakeProvider>, Tavily) {
    let network = Arc::new(FakeProvider::giving(vec![answer]));
    let service = Tavily(account(&network, Ok("key-1")));
    (network, service)
}

fn without_key(answer: Recorded) -> (Arc<FakeProvider>, ExaWithoutKey) {
    let network = Arc::new(FakeProvider::answering(vec![Ok(answer)]));
    let service = ExaWithoutKey {
        network: network.clone(),
    };
    (network, service)
}

fn no_key() -> Arc<dyn SearchService> {
    let missing = CredentialError::Missing(CredentialName("search".into()));
    Arc::new(Tavily(account(&Arc::default(), Err(missing))))
}

async fn search(services: Vec<Arc<dyn SearchService>>, arguments: Value) -> ToolOutcome {
    call(WebSearch::new(services), arguments, &run_scope()).await
}

/// Everything a model can ask for.
fn full_query() -> Value {
    json!({ "query": "dns in rust", "newer_than": "week", "only_sites": ["docs.rs"] })
}

fn asked_with(network: &FakeProvider) -> String {
    let signed = network.signed.lock().expect("no crash holds it");
    signed
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect()
}

#[tokio::test]
async fn tavily_is_asked_and_its_pages_are_listed() {
    let (network, service) = tavily(Ok(json!({ "results": [
        { "title": "One", "url": "https://docs.rs/one", "content": "first\n  line", "score": 0.8 },
        { "url": "https://docs.rs/two" },
    ]})));
    let text = done(search(vec![Arc::new(service)], full_query()).await);
    assert_eq!(
        text,
        "Tavily found:\n1. One\n   https://docs.rs/one\n   first line\n2. \n   https://docs.rs/two\n   \n"
    );
    let body = json!({ "query": "dns in rust", "max_results": 8, "time_range": "week", "include_domains": ["docs.rs"] });
    assert_eq!(network.body(0), body);
    assert_eq!(asked_with(&network), "authorization: Bearer key-1");
}

#[tokio::test]
async fn exa_is_asked_and_its_pages_are_listed() {
    let answer = json!({ "results": [
        { "title": null, "url": "https://docs.rs/one", "highlights": ["a", "b"] },
    ]});
    let network = Arc::new(FakeProvider::giving(vec![Ok(answer)]));
    let service = Exa {
        account: account(&network, Ok("key-2")),
        clock: Arc::new(Noon),
    };
    let text = done(search(vec![Arc::new(service)], full_query()).await);
    assert!(
        text.ends_with("https://docs.rs/one\n   a ... b\n"),
        "{text}"
    );
    let body = network.body(0);
    assert_eq!(body["startPublishedDate"], "2026-12-21T12:00:00.000Z");
    assert_eq!(body["includeDomains"], json!(["docs.rs"]));
    assert_eq!(asked_with(&network), "authorization: Bearer key-2");
}

#[tokio::test]
async fn exa_answers_without_a_key() {
    let text = "Title: One\nURL: https://a.com\nPublished: N/A\nAuthor: N/A\nHighlights:\nfirst\n\n---\n\nsecond\n\n---\n\n\
                Title: Two\nURL: https://b.com\nPublished: N/A\nAuthor: N/A\nHighlights:\nthird";
    let result = json!({ "result": { "content": [{ "type": "text", "text": text }] }, "id": 1 });
    let note = json!({ "method": "notifications/message" });
    let (network, service) = without_key(vec![Ok(note.to_string()), Ok(result.to_string())]);
    let shown = done(search(vec![Arc::new(service)], full_query()).await);
    assert!(
        shown.contains(
            "1. One\n   https://a.com\n   first --- second\n2. Two\n   https://b.com\n   third"
        ),
        "{shown}"
    );
    let arguments = &network.body(0)["params"]["arguments"];
    assert_eq!(
        arguments["objective"],
        "Find pages about: dns in rust. Only pages of these sites: docs.rs. Only pages from the last week."
    );
    assert_eq!(asked_with(&network), "");
}

#[tokio::test]
async fn the_next_service_is_asked_when_one_fails() {
    let (_, broken) = tavily(Err(status(432, "secret details")));
    let (_, works) = tavily(Ok(json!({ "results": [] })));
    let services: Vec<Arc<dyn SearchService>> = vec![no_key(), Arc::new(broken), Arc::new(works)];
    let text = done(search(services, json!({ "query": "x" })).await);
    assert_eq!(
        text,
        "Tavily found nothing. Use other words, or fewer limits.\nTavily has no searches left on this account."
    );
}

#[tokio::test]
async fn the_user_is_told_what_to_do_when_no_service_works() {
    let limit = json!({ "result": {
        "_meta": { "ai.exa/rateLimited": true },
        "content": [{ "type": "text", "text": "Sign in" }],
        "isError": true,
    }});
    let (_, service) = without_key(vec![Ok(limit.to_string())]);
    let (problem, text) =
        failed(search(vec![no_key(), Arc::new(service)], json!({ "query": "x" })).await);
    assert_eq!(problem, ToolProblem::WorkFailed);
    assert!(
        text.contains("Exa without a key has reached its free limit."),
        "{text}"
    );
    assert!(text.contains("free key of Tavily"), "{text}");
}

#[tokio::test]
async fn every_problem_of_a_service_has_words() {
    let table = [
        (Err(status(401, "")), "did not accept the key"),
        (Err(status(402, "")), "no searches left"),
        (Err(status(429, "")), "asked too often"),
        (Err(status(500, "oh")), "error 500: oh"),
        (Err(WireFailure::TimedOut), "did not answer in time"),
        (Ok(json!({ "other": 1 })), "unknown answer"),
    ];
    for (answer, expected) in table {
        let (_, service) = tavily(answer);
        let (_, text) = failed(search(vec![Arc::new(service)], json!({ "query": "x" })).await);
        assert!(text.contains(expected), "{text}");
        assert!(!text.contains("key-1"), "{text}");
    }
    for answer in [
        vec![],
        vec![Ok(
            json!({ "result": { "content": [{ "text": "changed" }] } }).to_string(),
        )],
    ] {
        let (_, service) = without_key(answer);
        let (_, text) = failed(search(vec![Arc::new(service)], json!({ "query": "x" })).await);
        assert!(
            text.contains("gave no answer") || text.contains("answered: changed"),
            "{text}"
        );
    }
}

#[tokio::test]
async fn a_secret_is_never_searched_for() {
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123";
    for arguments in [
        json!({ "query": secret }),
        json!({ "query": "x", "only_sites": [secret] }),
    ] {
        let (network, service) = tavily(Ok(json!({ "results": [] })));
        let (problem, text) = failed(search(vec![Arc::new(service)], arguments).await);
        assert_eq!(problem, ToolProblem::Refused);
        assert!(!text.contains(secret), "{text}");
        assert!(network.asked.lock().expect("no crash holds it").is_empty());
    }
}

/// Never answers, as a service that hangs.
struct Hangs;

#[async_trait]
impl SearchService for Hangs {
    fn name(&self) -> &'static str {
        "Hangs"
    }

    async fn search(
        &self,
        _: &WebQuery,
        scope: &RunScope,
    ) -> Result<Vec<FoundPage>, SearchProblem> {
        tokio::select! {
            () = scope.cancel.cancelled() => Err(SearchProblem::Cancelled),
            never = pending() => never,
        }
    }
}

#[tokio::test]
async fn stopping_the_run_stops_the_search_and_asks_nobody_else() {
    let (network, next) = tavily(Ok(json!({ "results": [] })));
    let scope = run_scope();
    scope.cancel.cancel();
    let tool = WebSearch::new(vec![Arc::new(Hangs), Arc::new(next)]);
    let outcome = call(tool, json!({ "query": "x" }), &scope).await;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: Vec::new() });
    assert!(network.asked.lock().expect("no crash holds it").is_empty());
}
