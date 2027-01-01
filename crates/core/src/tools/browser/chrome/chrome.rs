//! Chrome as a [`Browser`].

use std::{path::PathBuf, sync::Arc};

use async_trait::async_trait;
use tokio::sync::Mutex;

use super::{
    program::{find, Running, Visible},
    watched::Watched,
    window::Window,
};
use crate::{
    protocol::{PageView, Picture, RunScope},
    tools::{Act, Browser, BrowserError, LogLine, NewPage, PageTree, PictureOf, Reading},
};

/// The browser of one run. It is started with the first page, in a window that the user sees. When they close it, the next
/// page opens another one.
pub struct Chrome {
    program: PathBuf,
    visible: Visible,
    watched: Arc<Watched>,
    window: Mutex<Option<Arc<Window>>>,
}

impl Chrome {
    /// The browser that is installed, not started yet. `None` when there is none that we know.
    pub fn installed() -> Option<Self> {
        find().map(|program| Self::new(program, Visible::Yes))
    }

    /// The same, without a window.
    #[cfg(test)]
    pub(in crate::tools) fn unseen() -> Option<Self> {
        find().map(|program| Self::new(program, Visible::No))
    }

    fn new(program: PathBuf, visible: Visible) -> Self {
        Self {
            program,
            visible,
            watched: Arc::default(),
            window: Mutex::default(),
        }
    }

    async fn window(&self) -> Result<Arc<Window>, BrowserError> {
        self.window.lock().await.clone().ok_or(BrowserError::NoPage)
    }

    async fn start(&self) -> Result<Arc<Window>, BrowserError> {
        {
            let mut state = self.watched.state();
            // Those of a window that was closed are never answered.
            state.requests.clear();
            state.ports.clear();
            state.say_yes = false;
        }
        let running = Running::start(&self.program, self.visible)?;
        let window = Arc::new(Window::new(running, self.watched.clone()).await?);
        *self.window.lock().await = Some(window.clone());
        Ok(window)
    }
}

#[async_trait]
impl Browser for Chrome {
    async fn open(&self, page: NewPage, scope: &RunScope) -> Result<(), BrowserError> {
        let work = async {
            if let Ok(window) = self.window().await {
                match window.go(&page).await {
                    Err(BrowserError::NoPage) => {}
                    done => return done,
                }
            }
            self.start().await?.go(&page).await
        };
        tokio::select! {
            () = scope.cancel.cancelled() => Err(BrowserError::Cancelled),
            done = work => done,
        }
    }

    async fn look(&self) -> Result<PageTree, BrowserError> {
        self.window().await?.look().await
    }

    async fn act(&self, act: Act) -> Result<(), BrowserError> {
        self.window().await?.act_and_wait(act).await
    }

    async fn read(&self, what: Reading) -> Result<String, BrowserError> {
        self.window().await?.read(what).await
    }

    async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError> {
        self.window().await?.picture(of).await
    }

    async fn view(&self) -> Result<PageView, BrowserError> {
        Ok(self.window().await?.view.clone())
    }

    fn log(&self, after: u64) -> Vec<LogLine> {
        self.watched.log(after)
    }
}
