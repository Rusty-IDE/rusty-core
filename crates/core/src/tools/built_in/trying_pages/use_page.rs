//! The tool that uses the open page.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    all_steps::carry_out_all,
    pages::{finish, not_done, Found, Pages},
    steps::Step,
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome},
    tools::{Act, ToolAbout, TypedTool},
};

/// Clicks, types and checks on the open page.
pub struct UsePage(pub Arc<Pages>);

/// What to do.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsePageArguments {
    /// The steps, one after another. The first that fails ends it.
    steps: Vec<Step>,
    /// Answer yes when the page asks something in a dialog of the browser, such as whether to delete. Otherwise the answer is no.
    #[serde(default)]
    say_yes: bool,
}

impl UsePage {
    async fn work(
        &self,
        arguments: UsePageArguments,
        scope: &RunScope,
    ) -> Result<Found, ToolOutcome> {
        let (pages, yes) = (&self.0, arguments.say_yes);
        let told = pages.browser.act(Act::AnswerDialogs { yes }).await;
        told.map_err(not_done)?;
        carry_out_all(&arguments.steps, pages, not_done, scope).await
    }
}

#[async_trait]
impl TypedTool for UsePage {
    type Arguments = UsePageArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("use_page".into()),
            description: "Uses the page opened with open_page as a user would: clicks, types, presses keys, chooses, and \
                          checks with expect what is there afterwards. Returns how each step went, the new outline, and what \
                          went wrong meanwhile. Each step waits until the page has settled. Send all steps you are sure of in \
                          one call, and end with expect, because a click that works does not show that the app did the right \
                          thing."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            // Every step has a limit of its own.
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: UsePageArguments, scope: &RunScope) -> ToolOutcome {
        finish(self.work(arguments, scope), scope).await
    }
}
