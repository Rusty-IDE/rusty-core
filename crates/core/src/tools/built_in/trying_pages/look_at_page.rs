//! The tool that looks at the open page, and changes nothing.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::pages::{failed, finish, in_words, not_done, Pages};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{LogKind, LogLine, Reading, ToolAbout, TypedTool},
};

/// How long it may take. Only a page that hangs takes this long.
const LONGEST: Duration = Duration::from_secs(60);

/// How many lines of the log are shown, the newest ones.
const MOST_LINES: usize = 100;

/// Reads something of the open page.
pub struct LookAtPage(pub Arc<Pages>);

/// What to look at.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LookArguments {
    /// `outline`: everything on the page. `text`: only what can be read. `console`: what its scripts printed, and their errors.
    /// `requests`: what it loaded, with status and time. `element`: the size, place, colours and attributes of one thing.
    at: At,
    /// Which thing, for `element`: a short name such as `e3`, or what it is and its name, such as `heading "Orders"`.
    on: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum At {
    Outline,
    Text,
    Console,
    Requests,
    Element,
}

impl LookAtPage {
    async fn look(
        &self,
        arguments: LookArguments,
        scope: &RunScope,
    ) -> Result<String, ToolOutcome> {
        let pages = &self.0;
        // Also when only the log is read, so that a closed browser is noticed.
        let tree = pages.look().await.map_err(not_done)?;
        match arguments.at {
            At::Outline => Ok(pages.outline(&tree, scope)),
            At::Text => {
                let text = pages.browser.read(Reading::Text).await.map_err(not_done)?;
                Ok(pages.shown("the text of the page", &text, scope))
            }
            At::Console => Ok(self.log(&[LogKind::Message, LogKind::Error, LogKind::Notice])),
            At::Requests => Ok(self.log(&[LogKind::Request, LogKind::FailedRequest])),
            At::Element => {
                let bad = |why: String| failed(ToolProblem::BadArguments, why);
                let on = arguments
                    .on
                    .ok_or_else(|| bad("Say which one, in on.".into()))?;
                let node = pages.find(&on, &tree).map_err(bad)?;
                let element = node
                    .element
                    .ok_or_else(|| bad("It is no element.".into()))?;
                let read = pages.browser.read(Reading::Element(element)).await;
                read.map_err(not_done)
            }
        }
    }

    fn log(&self, kinds: &[LogKind]) -> String {
        let all = self.0.browser.log(0);
        let fits = |line: &&LogLine| kinds.contains(&line.kind);
        let lines: Vec<_> = all.iter().filter(fits).map(in_words).collect();
        let left_out = lines.len().saturating_sub(MOST_LINES);
        let shown = lines[left_out..].join("\n");
        match (lines.len(), left_out) {
            (0, _) => "Nothing yet.".into(),
            (_, 0) => shown,
            (_, more) => format!("[{more} older lines left out]\n{shown}"),
        }
    }
}

#[async_trait]
impl TypedTool for LookAtPage {
    type Arguments = LookArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("look_at_page".into()),
            description: "Looks at the page opened with open_page and changes nothing: its outline, its text, what its \
                          scripts printed, what it loaded, or the size and colours of one thing. Use it to find out why \
                          something does not work. You cannot see a picture of the page, so never say that it looks right."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::After(LONGEST),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: LookArguments, scope: &RunScope) -> ToolOutcome {
        finish(self.look(arguments, scope), scope).await
    }
}
