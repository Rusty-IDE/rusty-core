//! Exa without a key, through the server it offers to agents.
//!
//! Known weakness: the free limit is often reached, sometimes with the first search of a day. It is better than nothing
//! for a user without any key.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use super::{web_search::MOST_PAGES, FoundPage, SearchProblem, SearchService, WebQuery};
use crate::{
    models::{AuthHeaders, Transport, WireRequest},
    protocol::RunScope,
};

/// Searches with Exa's free access.
pub struct ExaWithoutKey {
    /// Sends the request.
    pub network: Arc<dyn Transport>,
}

#[async_trait]
impl SearchService for ExaWithoutKey {
    fn name(&self) -> &'static str {
        "Exa without a key"
    }

    async fn search(
        &self,
        query: &WebQuery,
        scope: &RunScope,
    ) -> Result<Vec<FoundPage>, SearchProblem> {
        let arguments = json!({
            "query": query.query,
            "objective": objective(query),
            "numResults": MOST_PAGES,
        });
        let request = WireRequest {
            url: "https://mcp.exa.ai/mcp".into(),
            headers: vec![(
                "accept".into(),
                "application/json, text/event-stream".into(),
            )],
            body: Some(json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "web_search_exa", "arguments": arguments },
            })),
            starts_slowly: false,
        };
        let no_key = AuthHeaders {
            headers: Vec::new(),
        };
        let mut answer = self.network.send(request, &no_key, scope).await?;
        while let Some(frame) = answer.next().await {
            // Whatever is no result, such as a note about progress, is skipped.
            let message = serde_json::from_str::<Value>(&frame?.data).unwrap_or_default();
            if let Some(result) = message.get("result") {
                return pages(result);
            }
        }
        Err(SearchProblem::Failed("gave no answer".into()))
    }
}

/// It has no fields for sites and age, but reads what is wanted.
fn objective(query: &WebQuery) -> String {
    let mut wanted = format!("Find pages about: {}.", query.query);
    if !query.only_sites.is_empty() {
        wanted += &format!(
            " Only pages of these sites: {}.",
            query.only_sites.join(", ")
        );
    }
    if let Some(age) = query.newer_than {
        wanted += &format!(" Only pages from the last {}.", age.name());
    }
    wanted
}

/// The answer is one text for a model. Each page in it begins with its title and address.
fn pages(result: &Value) -> Result<Vec<FoundPage>, SearchProblem> {
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    if result["_meta"]["ai.exa/rateLimited"] == true {
        return Err(SearchProblem::Failed("has reached its free limit".into()));
    }
    if result["isError"] == true {
        return Err(SearchProblem::Failed(format!("answered: {text}")));
    }
    let pages = text.split("\n---\n\nTitle: ").filter_map(|page| {
        let page = page.strip_prefix("Title: ").unwrap_or(page);
        let (title, rest) = page.split_once("\nURL: ")?;
        let (url, rest) = rest.split_once('\n')?;
        let (_, excerpt) = rest.split_once("Highlights:\n").unwrap_or(("", rest));
        Some(FoundPage {
            title: title.into(),
            url: url.into(),
            excerpt: excerpt.into(),
        })
    });
    let pages: Vec<_> = pages.collect();
    if pages.is_empty() {
        // It says in words that it found nothing, and could also change how it answers.
        return Err(SearchProblem::Failed(format!("answered: {text}")));
    }
    Ok(pages)
}
