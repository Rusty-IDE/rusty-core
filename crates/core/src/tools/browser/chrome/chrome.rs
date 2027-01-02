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
/// page opens another one. It does not matter whether Chrome ended with its window, or goes on without one as on a Mac.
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

    /// Closes the page behind the back of the run.
    #[cfg(test)]
    pub(in crate::tools) async fn close_page(&self) {
        self.window()
            .await
            .expect("the test should have opened a page before closing it")
            .close()
            .await;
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

    /// Ends a Chrome whose page is gone, so that none goes on without a window and nobody looks at how it was.
    async fn noticed<T>(
        &self,
        used: &Arc<Window>,
        done: Result<T, BrowserError>,
    ) -> Result<T, BrowserError> {
        if matches!(done, Err(BrowserError::NoPage)) {
            // Another one may have been opened meanwhile.
            self.window
                .lock()
                .await
                .take_if(|window| Arc::ptr_eq(window, used));
        }
        done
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
                match self.noticed(&window, window.go(&page).await).await {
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
        let window = self.window().await?;
        self.noticed(&window, window.look().await).await
    }

    async fn act(&self, act: Act) -> Result<(), BrowserError> {
        let window = self.window().await?;
        self.noticed(&window, window.act_and_wait(act).await).await
    }

    async fn read(&self, what: Reading) -> Result<String, BrowserError> {
        let window = self.window().await?;
        self.noticed(&window, window.read(what).await).await
    }

    async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError> {
        let window = self.window().await?;
        self.noticed(&window, window.picture(of).await).await
    }

    async fn view(&self) -> Result<PageView, BrowserError> {
        Ok(self.window().await?.view.clone())
    }

    fn log(&self, after: u64) -> Vec<LogLine> {
        self.watched.log(after)
    }
}
