//! A browser that shows what a test wants.

use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use tokio::sync::watch;

use crate::{
    protocol::{PageView, Picture, PictureData, PictureFormat, RunScope},
    tools::{Act, Browser, BrowserError, LogKind, LogLine, NewPage, PageTree, PictureOf, Reading},
};

/// A picture of this size that nobody can open.
pub fn picture(width: u32, height: u32) -> Picture {
    Picture {
        format: PictureFormat::Jpeg,
        width,
        height,
        data: PictureData::new("AAAA"),
    }
}

/// Shows one page after another: each act goes to the next, and the last one stays.
#[derive(Default)]
pub struct FakeBrowser(Mutex<State>);

#[derive(Default)]
struct State {
    pages: Vec<PageTree>,
    opened: Vec<NewPage>,
    acts: Vec<Act>,
    log: Vec<LogLine>,
}

impl FakeBrowser {
    /// Shows these, in order.
    pub fn with(pages: Vec<PageTree>) -> Self {
        let state = State {
            pages,
            ..State::default()
        };
        Self(Mutex::new(state))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What was opened.
    pub fn opened(&self) -> Vec<NewPage> {
        self.state().opened.clone()
    }

    /// What was done, without what is said about dialogs.
    pub fn acts(&self) -> Vec<Act> {
        let acts = self.state().acts.clone().into_iter();
        acts.filter(|act| !matches!(act, Act::AnswerDialogs { .. }))
            .collect()
    }

    /// Something happens on the page.
    pub fn happens(&self, kind: LogKind, text: &str) {
        let mut state = self.state();
        let number = state.log.len() as u64 + 1;
        state.log.push(LogLine {
            number,
            kind,
            text: text.into(),
        });
    }
}

#[async_trait]
impl Browser for FakeBrowser {
    async fn open(&self, page: NewPage, _: &RunScope) -> Result<(), BrowserError> {
        self.state().opened.push(page);
        Ok(())
    }

    async fn look(&self) -> Result<PageTree, BrowserError> {
        let page = self.state().pages.first().cloned();
        page.ok_or(BrowserError::NoPage)
    }

    async fn act(&self, act: Act) -> Result<(), BrowserError> {
        let mut state = self.state();
        if state.pages.is_empty() {
            return Err(BrowserError::NoPage);
        }
        if !matches!(act, Act::AnswerDialogs { .. }) && state.pages.len() > 1 {
            state.pages.remove(0);
        }
        state.acts.push(act);
        Ok(())
    }

    async fn read(&self, _: Reading) -> Result<String, BrowserError> {
        Ok("Welcome\nback".into())
    }

    async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError> {
        Ok(match of {
            PictureOf::Window => picture(1_280, 800),
            PictureOf::Element(_) => picture(200, 100),
        })
    }

    async fn view(&self) -> Result<PageView, BrowserError> {
        Ok(PageView::new(watch::channel(None).1))
    }

    fn log(&self, after: u64) -> Vec<LogLine> {
        let state = self.state();
        let new = state.log.iter().filter(|line| line.number > after);
        new.cloned().collect()
    }
}
