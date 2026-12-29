//! The tool that searches the web.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;

use super::{FoundPage, SearchProblem, SearchService, WebQuery};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{ToolAbout, TypedTool},
    web::no_secrets::no_secrets,
};

/// How many pages a search gives. With more, some services ask for more money, and the model reads more than it needs.
pub(super) const MOST_PAGES: usize = 8;

/// How much is shown of each page, in letters. Enough to choose the right one.
pub(super) const LONGEST_EXCERPT: usize = 1_000;

/// Searches the web.
pub struct WebSearch {
    services: Vec<Arc<dyn SearchService>>,
}

/// What came of asking the services.
struct Answered {
    /// The service and its pages. `None` when none of them worked.
    found: Option<(&'static str, Vec<FoundPage>)>,
    /// What was wrong with the ones asked before.
    problems: Vec<String>,
}

impl WebSearch {
    /// Asks these services in this order.
    pub fn new(services: Vec<Arc<dyn SearchService>>) -> Self {
        Self { services }
    }

    /// The first answer. One without a key is passed over in silence: the user chose not to use it.
    ///
    /// `Err` when the run was cancelled.
    async fn ask(&self, query: &WebQuery, scope: &RunScope) -> Result<Answered, ToolOutcome> {
        let mut problems = Vec::new();
        for service in &self.services {
            match service.search(query, scope).await {
                Ok(pages) => {
                    let found = Some((service.name(), pages));
                    return Ok(Answered { found, problems });
                }
                Err(SearchProblem::NoKey) => {}
                Err(SearchProblem::Cancelled) => {
                    return Err(ToolOutcome::Stopped { facts: Vec::new() });
                }
                Err(SearchProblem::Failed(why)) => {
                    problems.push(format!("{} {why}.", service.name()));
                }
            }
        }
        Ok(Answered {
            found: None,
            problems,
        })
    }
}

#[async_trait]
impl TypedTool for WebSearch {
    type Arguments = WebQuery;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("web_search".into()),
            description: "Searches the public web and gives titles, addresses and short excerpts of pages. Use it for \
                          what the project cannot tell and may be newer than your knowledge. Read a page with web_fetch \
                          before you rely on it, and name your sources with their addresses."
                .into(),
            access: vec![Access::Network],
            extra_access: Vec::new(),
            // Each service limits itself, and there are three.
            timeout: Timeout::After(Duration::from_secs(180)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, query: WebQuery, scope: &RunScope) -> ToolOutcome {
        let words = [vec![query.query.clone()], query.only_sites.clone()].concat();
        if let Err(refused) = no_secrets(&words.join(" ")) {
            return refused;
        }
        let answered = match self.ask(&query, scope).await {
            Ok(answered) => answered,
            Err(stopped) => return stopped,
        };
        let problems = answered.problems.join(" ");
        match answered.found {
            Some((service, pages)) => ToolOutcome::Done {
                text: format!("{}{problems}", show(service, &pages)),
                facts: Vec::new(),
            },
            None => ToolOutcome::Failed {
                problem: ToolProblem::WorkFailed,
                text: format!(
                    "The web cannot be searched now. {problems} Do not try again in this run. Tell the user, and that \
                     a free key of Tavily makes searching reliable."
                ),
                facts: Vec::new(),
            },
        }
    }
}

/// The pages as a list. It ends with a new line, for what may follow.
fn show(service: &str, pages: &[FoundPage]) -> String {
    if pages.is_empty() {
        return format!("{service} found nothing. Use other words, or fewer limits.\n");
    }
    let mut shown = format!("{service} found:\n");
    for (number, page) in (1..).zip(pages) {
        let excerpt = one_line(&page.excerpt);
        let title = one_line(&page.title);
        shown += &format!("{number}. {title}\n   {}\n   {excerpt}\n", page.url);
    }
    shown
}

fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").chars().take(LONGEST_EXCERPT).collect()
}
