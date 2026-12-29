//! The tool that reads a page.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{page_reader::PageReader, page_text::page_text};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{KeptOutputs, ToolAbout, TypedTool},
    web::no_secrets::no_secrets,
};

/// Reads pages.
pub struct WebFetch {
    pages: PageReader,
    /// Where the rest of a long page is kept.
    outputs: Arc<KeptOutputs>,
}

/// What to read.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FetchArguments {
    /// The full address, with https://.
    url: String,
}

/// A page as text.
struct Text {
    address: String,
    text: String,
    was_cut: bool,
}

impl WebFetch {
    /// Reads pages with this reader.
    pub fn new(pages: PageReader, outputs: Arc<KeptOutputs>) -> Self {
        Self { pages, outputs }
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

    /// The beginning of a page, and how to read the rest.
    fn show(&self, page: &Text, scope: &RunScope) -> String {
        let mut shown = format!("The page {} says:\n", page.address);
        shown += &self
            .outputs
            .beginning(scope.conversation, &page.address, &page.text);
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
                          a page you read. It cannot sign in, run JavaScript or read pages on this computer."
                .into(),
            access: vec![Access::Network],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(60)),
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
                text: self.show(&page, scope),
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
