//! Asks the real web. By hand, because it needs a network and uses up free searches:
//!
//! `TAVILY_API_KEY=<key> cargo test -p rusty-core --lib real_web -- --ignored --nocapture`

use std::sync::Arc;

use serde_json::json;

use super::support::{call, done};
use crate::{
    models::Http,
    protocol::CredentialName,
    test_support::{fake_provider::FakeCredentials, run_scope},
    web::{
        pages::{is_public, PageReader, WebFetch},
        searching::WebSearch,
        ExaWithoutKey, SearchService, Tavily, WithKey,
    },
};

#[tokio::test]
#[ignore = "uses the network"]
async fn real_web_page() {
    let tool = WebFetch::new(
        PageReader::new(is_public).expect("encryption works"),
        Arc::default(),
        None,
    );
    let page = json!({ "url": "http://docs.rs/reqwest" });
    println!("{}", done(call(tool, page, &run_scope()).await));
}

#[tokio::test]
#[ignore = "uses the network and a free search"]
async fn real_web_search() {
    let network = Arc::new(Http::new().expect("encryption works"));
    let service: Arc<dyn SearchService> = match std::env::var("TAVILY_API_KEY") {
        Ok(key) => Arc::new(Tavily(WithKey {
            network,
            credentials: Arc::new(FakeCredentials::holding(&key)),
            key: CredentialName("tavily".into()),
        })),
        Err(_) => Arc::new(ExaWithoutKey { network }),
    };
    let query = json!({ "query": "custom dns resolver for reqwest", "only_sites": ["docs.rs"] });
    println!(
        "{:?}",
        call(WebSearch::new(vec![service]), query, &run_scope()).await
    );
}
