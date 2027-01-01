//! The tool that uses the real mouse and keyboard, when nothing else works.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::windows::{not_done, Windows};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem},
    tools::{
        built_in::trying_pages::{failed, finish, step, why},
        ByHand, HandStep, MouseClick, PageTree, Spot, ToolAbout, TypedTool,
    },
};

/// The most steps of one call. The user reads them all before they allow it.
const MOST_STEPS: usize = 10;

/// Clicks and types like a hand.
pub struct UseMouse(pub Arc<Windows>);

/// What to do.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UseMouseArguments {
    /// The job of the app, when several run. The last one when left out.
    job: Option<u32>,
    /// Why use_window cannot do it, in one sentence. The user reads it and decides.
    why: String,
    /// The steps, one after another.
    steps: Vec<MouseStep>,
}

/// One step.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MouseStep {
    /// What to do. `type` types into what has the focus.
    #[serde(rename = "do")]
    what: What,
    /// Where: a short name from the outline such as `e3`. Or give `at`.
    on: Option<String>,
    /// Where: the pixels to the right and down on the last picture of the whole window.
    at: Option<[f64; 2]>,
    /// For `drag`: where to, in the same pixels.
    to: Option<[f64; 2]>,
    /// For `type` the text, and for `press` the key such as `Enter` or `Command+s`.
    text: Option<String>,
    /// For `scroll`: how many lines down. Less than 0 goes up.
    lines: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum What {
    Click,
    DoubleClick,
    RightClick,
    Drag,
    Scroll,
    Type,
    Press,
}

impl UseMouse {
    async fn work(
        &self,
        arguments: UseMouseArguments,
        scope: &RunScope,
    ) -> Result<String, ToolOutcome> {
        let bad = |why: String| failed(ToolProblem::BadArguments, why);
        let count = arguments.steps.len();
        if count == 0 || count > MOST_STEPS {
            return Err(bad(format!("Give between 1 and {MOST_STEPS} steps.")));
        }
        if arguments.why.trim().is_empty() {
            return Err(bad("Say why use_window cannot do it.".into()));
        }
        let (app, name) = self.0.choose(arguments.job)?;
        let pages = &self.0.pages;
        let tree = pages.look().await.map_err(not_done)?;
        let steps = arguments.steps.iter().map(|step| self.hand(step, &tree));
        let work = ByHand {
            app: name,
            why: arguments.why,
            steps: steps.collect::<Result<_, _>>().map_err(bad)?,
        };
        let words: Vec<_> = work.steps.iter().map(HandStep::in_words).collect();
        let title = format!("with the mouse: {}", words.join(", "));
        let done = self.0.desktop.by_hand(app, work, scope);
        let done = step(title, done, why, scope).await;
        done.map_err(not_done)?;
        let report = pages.report(scope).await.map_err(not_done)?;
        Ok(format!(
            "Done. Check what it did with use_window or look_at_window.\n\n{report}"
        ))
    }

    fn hand(&self, step: &MouseStep, tree: &PageTree) -> Result<HandStep, String> {
        let text = || step.text.clone().ok_or("This step needs text.");
        let click = |how| {
            Ok(HandStep::Click {
                at: self.place(step, tree)?,
                how,
            })
        };
        match step.what {
            What::Click => click(MouseClick::Once),
            What::DoubleClick => click(MouseClick::Twice),
            What::RightClick => click(MouseClick::Right),
            What::Drag => {
                let to = step.to.ok_or("Say where to drag it, in to.")?;
                Ok(HandStep::Drag {
                    from: self.place(step, tree)?,
                    to: on_picture(to),
                })
            }
            What::Scroll => Ok(HandStep::Scroll {
                at: self.place(step, tree)?,
                lines: step.lines.ok_or("Say how far, in lines.")?,
            }),
            What::Type => Ok(HandStep::Type(text()?)),
            What::Press => Ok(HandStep::Press(text()?)),
        }
    }

    /// What can be pressed directly is not clicked.
    fn place(&self, step: &MouseStep, tree: &PageTree) -> Result<Spot, String> {
        let Some(on) = &step.on else {
            let at = step.at.ok_or("Say where, in on or at.")?;
            return Ok(on_picture(at));
        };
        let node = self.0.pages.find(on, tree)?;
        if node.usable && step.what == What::Click {
            return Err(format!(
                "{on} can be used directly. Do that with use_window."
            ));
        }
        Ok(Spot::Element {
            id: node.element.ok_or("It is no element.")?,
            name: format!("{} {:?}", node.role, node.name),
        })
    }
}

fn on_picture([x, y]: [f64; 2]) -> Spot {
    Spot::OnPicture { x, y }
}

#[async_trait]
impl TypedTool for UseMouse {
    type Arguments = UseMouseArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("use_mouse".into()),
            description: "Takes the user's real mouse and keyboard for a moment to use the front window of a desktop app that you \
                          started with run_app. Only a last resort: first try use_window, and use this only for what it cannot \
                          do, such as an app that draws its own controls. The user is asked every time and cannot work \
                          meanwhile, so put all you need into one call. Take a picture with look_at_window first to know where \
                          things are."
                .into(),
            access: vec![Access::RunCommands],
            extra_access: Vec::new(),
            // It waits for the user.
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: UseMouseArguments, scope: &RunScope) -> ToolOutcome {
        finish(self.work(arguments, scope), scope).await
    }
}
