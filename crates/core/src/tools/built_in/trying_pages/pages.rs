//! The page that the three tools share.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{numbers::Numbers, outline::outline, target::Target, telling::shown};
use crate::{
    protocol::{AppTriedBy, Fact, LiveEvent, Picture, RunScope, ToolOutcome, ToolProblem},
    tools::{
        built_in::running::KeptOutputs, Browser, BrowserError, LogKind, LogLine, PageNode, PageTree,
    },
};

/// The most lines of a text that the model is shown. The start of a page matters more than its end.
const MOST_LINES: usize = 250;

/// The most bytes of it.
const MOST_BYTES: usize = 24_000;

/// The most lines about what happened after one call.
const MOST_NEWS: usize = 20;

/// The page of one run, and what the model knows about it.
pub struct Pages {
    pub(in crate::tools::built_in) browser: Arc<dyn Browser>,
    /// What it proves when something was checked.
    pub(in crate::tools::built_in) tried: AppTriedBy,
    outputs: Arc<KeptOutputs>,
    known: Mutex<Known>,
}

/// What the model knows.
#[derive(Default)]
struct Known {
    numbers: Numbers,
    document: String,
    outline: String,
    /// The last line of the log that it was told.
    told: u64,
}

impl Pages {
    /// Uses this browser, and keeps long texts.
    pub fn new(browser: Arc<dyn Browser>, outputs: Arc<KeptOutputs>, tried: AppTriedBy) -> Self {
        Self {
            browser,
            tried,
            outputs,
            known: Mutex::default(),
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is on the page now.
    pub(in crate::tools::built_in) async fn look(&self) -> Result<PageTree, BrowserError> {
        let tree = self.browser.look().await?;
        let mut known = self.known();
        if known.document != tree.document {
            known.numbers.forget();
            known.document.clone_from(&tree.document);
        }
        Ok(tree)
    }

    /// The thing on the page that the model named. The error is for the model.
    pub(in crate::tools::built_in) fn find<'a>(
        &self,
        target: &str,
        tree: &'a PageTree,
    ) -> Result<&'a PageNode, String> {
        let mut known = self.known();
        Target::new(target).find(&tree.nodes, &mut known.numbers)
    }

    /// The whole page as text.
    pub(in crate::tools::built_in) fn outline(&self, tree: &PageTree, scope: &RunScope) -> String {
        let text = {
            let mut known = self.known();
            let text = outline(tree, &mut known.numbers);
            known.outline.clone_from(&text);
            text
        };
        self.shown("the outline", &text, scope)
    }

    /// The page after something was done, and what happened meanwhile. The user sees where it is, too.
    pub(in crate::tools::built_in) async fn report(
        &self,
        scope: &RunScope,
    ) -> Result<String, BrowserError> {
        let before = self.known().outline.clone();
        let tree = self.look().await?;
        shown(&tree, self, scope).await;
        let page = self.outline(&tree, scope);
        let page = if self.known().outline == before {
            "Everything looks as before.".into()
        } else {
            page
        };
        Ok(format!("{page}{}", self.news()))
    }

    /// What went wrong since the model was last told, or what the browser did by itself. Empty when there is nothing.
    pub(in crate::tools::built_in) fn news(&self) -> String {
        let mut known = self.known();
        let lines = self.browser.log(known.told);
        known.told = lines.last().map_or(known.told, |line| line.number);
        let matters = |line: &&LogLine| match line.kind {
            LogKind::Error | LogKind::FailedRequest | LogKind::Notice => true,
            LogKind::Message | LogKind::Request => false,
        };
        let lines: Vec<_> = lines.iter().filter(matters).map(in_words).collect();
        if lines.is_empty() {
            return String::new();
        }
        let more = lines.len().saturating_sub(MOST_NEWS);
        let more = match more {
            0 => String::new(),
            more => format!("\n[{more} more; look_at_page shows them]"),
        };
        let shown: Vec<_> = lines.into_iter().take(MOST_NEWS).collect();
        format!("\n\nMeanwhile:\n{}{more}", shown.join("\n"))
    }

    /// The start of a text. When it is long, all of it is kept for `read_output`.
    pub(in crate::tools::built_in) fn shown(
        &self,
        what: &str,
        text: &str,
        scope: &RunScope,
    ) -> String {
        let mut short = String::new();
        for line in text.lines().take(MOST_LINES) {
            if short.len() + line.len() > MOST_BYTES {
                break;
            }
            short += line;
            short.push('\n');
        }
        let all = text.lines().count();
        let shown = short.lines().count();
        if shown == all {
            return short.trim_end().into();
        }
        let number = self.outputs.keep(scope.conversation, what.into(), text);
        format!("{short}[{shown} of {all} lines; read_output {number} has all of them]")
    }
}

/// A line of the log for the model.
pub(in crate::tools::built_in) fn in_words(line: &LogLine) -> String {
    let kind = match line.kind {
        LogKind::Message => "console",
        LogKind::Error => "error",
        LogKind::Request => "request",
        LogKind::FailedRequest => "failed request",
        LogKind::Notice => "notice",
    };
    format!("- {kind}: {}", line.text)
}

/// What the model is told when the browser did not do it.
pub(in crate::tools::built_in) fn not_done(error: BrowserError) -> ToolOutcome {
    let (problem, text) = match error {
        BrowserError::Cancelled => return ToolOutcome::Stopped { facts: Vec::new() },
        BrowserError::Refused(why) => {
            let why = why.map_or_else(String::new, |why| format!(": {}", why.0));
            let text =
                format!("The page was refused{why}. Do not try to reach the same in another way.");
            (ToolProblem::Refused, text)
        }
        BrowserError::NoPage => (
            ToolProblem::BadArguments,
            "No page is open, or the browser was closed. Open one with open_page, which starts the browser again, and go on \
             from there. Whatever was typed or signed in before is gone."
                .into(),
        ),
        BrowserError::Failed(why) => (ToolProblem::WorkFailed, why),
    };
    failed(problem, text)
}

pub(in crate::tools::built_in) fn failed(problem: ToolProblem, text: String) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text,
        facts: Vec::new(),
    }
}

/// The same in one line, for the user.
pub(in crate::tools::built_in) fn why(error: &BrowserError) -> String {
    match error {
        BrowserError::Cancelled => "Stopped.".into(),
        BrowserError::Refused(_) => "You refused it.".into(),
        BrowserError::NoPage => "The browser was closed.".into(),
        BrowserError::Failed(why) => why.clone(),
    }
}

/// What a tool found out.
pub(in crate::tools::built_in) struct Found {
    text: String,
    facts: Vec<Fact>,
}

impl From<String> for Found {
    fn from(text: String) -> Self {
        Self {
            text,
            facts: Vec::new(),
        }
    }
}

impl Found {
    /// The app did what it should.
    pub fn tried(text: String, by: AppTriedBy) -> Self {
        Self {
            text,
            facts: vec![Fact::AppTried { by }],
        }
    }

    /// A picture, which the user sees at once.
    pub fn picture(text: String, picture: Picture, by: AppTriedBy, scope: &RunScope) -> Self {
        if let Some(call) = scope.call.clone() {
            let picture = picture.clone();
            scope.live.send(LiveEvent::PictureTaken { call, picture });
        }
        Self {
            text,
            facts: vec![Fact::PictureTaken(picture), Fact::AppTried { by }],
        }
    }
}

/// The outcome of work that ends when the run is cancelled.
pub(in crate::tools::built_in) async fn finish(
    work: impl std::future::Future<Output = Result<impl Into<Found>, ToolOutcome>>,
    scope: &RunScope,
) -> ToolOutcome {
    let done = tokio::select! {
        () = scope.cancel.cancelled() => return ToolOutcome::Stopped { facts: Vec::new() },
        done = work => done,
    };
    match done {
        Ok(found) => {
            let Found { text, facts } = found.into();
            ToolOutcome::Done { text, facts }
        }
        Err(outcome) => outcome,
    }
}
