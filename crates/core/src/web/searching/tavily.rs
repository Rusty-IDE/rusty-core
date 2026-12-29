//! Tavily. The first 1,000 searches of a month are free, and it needs no payment card.
//!
//! See <https://docs.tavily.com/documentation/api-reference/endpoint/search>.

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;

use super::{
    web_search::MOST_PAGES, with_key::results, FoundPage, SearchProblem, SearchService, WebQuery,
    WithKey,
};
use crate::protocol::RunScope;

/// Searches with Tavily.
pub struct Tavily(pub WithKey);

#[derive(Deserialize)]
struct Found {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    content: String,
}

#[async_trait]
impl SearchService for Tavily {
    fn name(&self) -> &'static str {
        "Tavily"
    }

    async fn search(
        &self,
        query: &WebQuery,
        scope: &RunScope,
    ) -> Result<Vec<FoundPage>, SearchProblem> {
        let body = json!({
            "query": query.query,
            "max_results": MOST_PAGES,
            "time_range": query.newer_than.map(super::MaximumAge::name),
            "include_domains": query.only_sites,
        });
        let answer = self.0.ask("https://api.tavily.com/search", body, scope);
        let found = results::<Found>(answer.await?)?.into_iter();
        Ok(found
            .map(|page| FoundPage {
                title: page.title,
                url: page.url,
                excerpt: page.content,
            })
            .collect())
    }
}
