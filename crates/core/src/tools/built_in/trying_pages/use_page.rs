//! The tool that uses the open page.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    pages::{failed, finish, not_done, Pages},
    steps::{NotDone, Step},
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{Act, ToolAbout, TypedTool},
};

/// The most steps of one call.
const MOST_STEPS: usize = 40;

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
    ) -> Result<String, ToolOutcome> {
        let (pages, steps) = (&self.0, arguments.steps);
        if steps.is_empty() || steps.len() > MOST_STEPS {
            let why = format!("Give between 1 and {MOST_STEPS} steps.");
            return Err(failed(ToolProblem::BadArguments, why));
        }
        let yes = arguments.say_yes;
        let told = pages.browser.act(Act::AnswerDialogs { yes }).await;
        told.map_err(not_done)?;
        let mut lines = Vec::new();
        let mut broke = false;
        for (place, step) in steps.iter().enumerate() {
            let title = format!("{}. {}", place + 1, step.title());
            match step.carry_out(pages).await {
                Ok(()) => lines.push(format!("{title}: done")),
                Err(NotDone::Browser(error)) => return Err(not_done(error)),
                Err(NotDone::Because(why)) => {
                    lines.push(format!("{title}: FAILED. {why}"));
                    let left = steps.len() - place - 1;
                    if left > 0 {
                        lines.push(format!("The {left} steps after it were not done."));
                    }
                    broke = true;
                    break;
                }
            }
        }
        let report = pages.report(scope).await.map_err(not_done)?;
        let text = format!("{}\n\n{report}", lines.join("\n"));
        if broke {
            Err(failed(ToolProblem::WorkFailed, text))
        } else {
            Ok(text)
        }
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
