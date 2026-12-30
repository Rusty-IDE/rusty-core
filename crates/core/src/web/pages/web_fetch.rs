//! The tool that reads a page.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{page_reader::PageReader, page_text::page_text};
use crate::{
    protocol::{Access, Model, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{quote_parts, KeptOutputs, ToolAbout, TypedTool},
    web::no_secrets::no_secrets,
};

/// A page with at most this many letters is shown whole.
const SHORT: usize = 4_000;

/// Reads pages.
pub struct WebFetch {
    pages: PageReader,
    /// Where the rest of a long page is kept.
    outputs: Arc<KeptOutputs>,
    /// Finds what a long page says about a request.
    small_model: Option<Arc<dyn Model>>,
}

/// What to read.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FetchArguments {
    /// The full address, with https://.
    url: String,
    /// What you want to know from a long page, as a precise question. You then get what it says about that, word for word.
    request: Option<String>,
}

/// A page as text.
struct Text {
    address: String,
    text: String,
    was_cut: bool,
}

impl WebFetch {
    /// Reads pages with this reader.
    pub fn new(
        pages: PageReader,
        outputs: Arc<KeptOutputs>,
        small_model: Option<Arc<dyn Model>>,
    ) -> Self {
        Self {
            pages,
            outputs,
            small_model,
        }
    }

    async fn read(&self, address: &str) -> Result<Text, String> {
        let page = self.pages.read(address).await?;
        // A large page takes a moment, and other runs should not wait for it.
        let read = tokio::task::spawn_blocking(move || {
            page_text(&page).map(|text| Text {
                address: page.address,
                text,
                was_cut: page.was_cut,
            })
        });
        let text = read.await;
        text.map_err(|_| "its content is broken".to_owned())?
    }

    /// What a page says about the request. Without one, or when the page is short, its beginning, and how to read the rest.
    async fn show(&self, page: &Text, request: Option<&str>, scope: &RunScope) -> String {
        let (chat, address) = (scope.conversation, &page.address);
        let request = request.filter(|_| page.text.len() > SHORT);
        let mut shown = if let Some(request) = request {
            let small_model = self.small_model.as_ref();
            let parts = quote_parts(small_model, address, request, &page.text, scope).await;
            let number = self.outputs.keep(chat, address.clone(), &page.text);
            let count = page.text.lines().count();
            format!(
                "From the page {address}, about \"{request}\":\n{parts}\n[These are parts of {count} lines. read_output \
                 {number} has all of them, and can find words in them.]"
            )
        } else {
            let beginning = self.outputs.beginning(chat, address, &page.text);
            format!("The page {address} says:\n{beginning}")
        };
        if page.was_cut {
            shown += "\n[The page is very long, and its end was not read.]";
        }
        shown
    }
}

#[async_trait]
impl TypedTool for WebFetch {
    type Arguments = FetchArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("web_fetch".into()),
            description: "Reads a public web page as text. Use it for an address from the user, from web_search or from \
                          a page you read. Say in request what you want to know, and a long page gives only what it \
                          says about that. It cannot sign in, run JavaScript or read pages on this computer."
                .into(),
            access: vec![Access::Network],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(120)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: FetchArguments, scope: &RunScope) -> ToolOutcome {
        if let Err(refused) = no_secrets(&arguments.url) {
            return refused;
        }
        let read = tokio::select! {
            read = self.read(&arguments.url) => read,
            () = scope.cancel.cancelled() => return ToolOutcome::Stopped { facts: Vec::new() },
        };
        match read {
            Ok(page) => ToolOutcome::Done {
                text: self.show(&page, arguments.request.as_deref(), scope).await,
                facts: Vec::new(),
            },
            Err(problem) => ToolOutcome::Failed {
                problem: ToolProblem::WorkFailed,
                text: format!(
                    "{} cannot be read: {problem}. Use another page.",
                    arguments.url
                ),
                facts: Vec::new(),
            },
        }
    }
}
