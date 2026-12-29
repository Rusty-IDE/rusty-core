//! Exa, with the user's key.
//!
//! See <https://exa.ai/docs/reference/search>.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{SecondsFormat, TimeDelta};
use serde::Deserialize;
use serde_json::json;

use super::{
    web_search::{LONGEST_EXCERPT, MOST_PAGES},
    with_key::results,
    FoundPage, SearchProblem, SearchService, WebQuery, WithKey,
};
use crate::protocol::{Clock, RunScope};

/// Searches with Exa.
pub struct Exa {
    /// The user's account.
    pub account: WithKey,
    /// Exa wants a date and not an age.
    pub clock: Arc<dyn Clock>,
}

#[derive(Deserialize)]
struct Found {
    url: String,
    /// `null` when the page has none.
    title: Option<String>,
    #[serde(default)]
    highlights: Vec<String>,
}

#[async_trait]
impl SearchService for Exa {
    fn name(&self) -> &'static str {
        "Exa"
    }

    async fn search(
        &self,
        query: &WebQuery,
        scope: &RunScope,
    ) -> Result<Vec<FoundPage>, SearchProblem> {
        let oldest = query.newer_than.map(|age| {
            let oldest = self.clock.now() - TimeDelta::days(age.days());
            oldest.to_rfc3339_opts(SecondsFormat::Millis, true)
        });
        let mut body = json!({
            "query": query.query,
            "numResults": MOST_PAGES,
            "startPublishedDate": oldest,
            "contents": { "highlights": { "maxCharacters": LONGEST_EXCERPT } },
        });
        if !query.only_sites.is_empty() {
            body["includeDomains"] = json!(query.only_sites);
        }
        let answer = self.account.ask("https://api.exa.ai/search", body, scope);
        let found = results::<Found>(answer.await?)?.into_iter();
        Ok(found
            .map(|page| FoundPage {
                title: page.title.unwrap_or_default(),
                url: page.url,
                excerpt: page.highlights.join(" ... "),
            })
            .collect())
    }
}
