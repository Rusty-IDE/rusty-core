//! The window that the three tools share.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use tokio::sync::watch;

use crate::{
    protocol::{
        AppTriedBy, PageFrame, PageView, Picture, PictureFormat, RunScope, ToolOutcome, ToolProblem,
    },
    tools::{
        built_in::{
            running::KeptOutputs,
            trying_apps::Apps,
            trying_pages::{failed, Pages},
        },
        Act, AppProcess, Browser, BrowserError, Desktop, LogLine, NewPage, PageNode, PageTree,
        PictureOf, Reading,
    },
};

/// The windows of the apps of one run, and what the model knows about them.
pub struct Windows {
    pub(super) desktop: Arc<dyn Desktop>,
    window: Arc<OneWindow>,
    pub(super) pages: Pages,
    apps: Arc<Apps>,
}

impl Windows {
    /// Uses the windows of these apps, and keeps long texts.
    pub fn new(desktop: Arc<dyn Desktop>, apps: Arc<Apps>, outputs: Arc<KeptOutputs>) -> Self {
        let window = Arc::new(OneWindow {
            desktop: desktop.clone(),
            app: Mutex::default(),
            frames: watch::Sender::new(None),
        });
        Self {
            desktop,
            pages: Pages::new(window.clone(), outputs, AppTriedBy::Window),
            window,
            apps,
        }
    }

    /// Goes on with the app of this job, or the last one. Its name is for the user.
    pub(super) fn choose(&self, job: Option<u32>) -> Result<(AppProcess, String), ToolOutcome> {
        let app = self.apps.running(job);
        let app = app.and_then(|app| Some((app.process?, app.command.program)));
        let Some((process, program)) = app else {
            let text = "No such app runs. Start it with run_app.";
            return Err(failed(ToolProblem::BadArguments, text.into()));
        };
        let process = AppProcess(process);
        *self
            .window
            .app
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(process);
        let name = program.rsplit('/').next().unwrap_or_default();
        Ok((process, name.into()))
    }
}

/// The windows of the chosen app, as if they were a page.
struct OneWindow {
    desktop: Arc<dyn Desktop>,
    app: Mutex<Option<AppProcess>>,
    frames: watch::Sender<Option<PageFrame>>,
}

impl OneWindow {
    fn app(&self) -> Result<AppProcess, BrowserError> {
        let app = *self.app.lock().unwrap_or_else(PoisonError::into_inner);
        app.ok_or(BrowserError::NoPage)
    }

    /// Lets the user see it. Without the right to take pictures they only see the steps.
    fn show(&self, picture: &Picture) {
        let PictureFormat::Jpeg = picture.format;
        self.frames.send_replace(Some(PageFrame {
            width: picture.width,
            height: picture.height,
            data: picture.data.clone(),
        }));
    }
}

#[async_trait]
impl Browser for OneWindow {
    async fn open(&self, _: NewPage, _: &RunScope) -> Result<(), BrowserError> {
        Err(BrowserError::Failed("A window cannot open a page.".into()))
    }

    async fn look(&self) -> Result<PageTree, BrowserError> {
        self.desktop.look(self.app()?).await
    }

    async fn act(&self, act: Act) -> Result<(), BrowserError> {
        self.desktop.act(self.app()?, act).await
    }

    async fn read(&self, what: Reading) -> Result<String, BrowserError> {
        let Reading::Text = what else {
            return Err(BrowserError::Failed("Only the text can be read.".into()));
        };
        let mut lines = Vec::new();
        collect_text(&self.look().await?.nodes, &mut lines);
        Ok(lines.join("\n"))
    }

    async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError> {
        let picture = self.desktop.picture(self.app()?, of).await?;
        if of == PictureOf::Window {
            self.show(&picture);
        }
        Ok(picture)
    }

    async fn view(&self) -> Result<PageView, BrowserError> {
        // The steps can be followed without it.
        self.picture(PictureOf::Window).await.ok();
        Ok(PageView::new(self.frames.subscribe()))
    }

    fn log(&self, _: u64) -> Vec<LogLine> {
        Vec::new()
    }
}

fn collect_text(nodes: &[PageNode], lines: &mut Vec<String>) {
    for node in nodes {
        let texts = [Some(&node.name), node.value.as_ref()];
        let texts = texts.into_iter().flatten().filter(|text| !text.is_empty());
        lines.extend(texts.cloned());
        collect_text(&node.children, lines);
    }
}

/// What the model is told when it was not done.
pub(super) fn not_done(error: BrowserError) -> ToolOutcome {
    let (problem, text) = match error {
        BrowserError::Cancelled => return ToolOutcome::Stopped { facts: Vec::new() },
        BrowserError::Refused(why) => {
            let why = why.map_or_else(String::new, |why| format!(": {}", why.0));
            let text = format!(
                "The user does not want the mouse used{why}. Do not ask for it again. Say in your answer what you could not try."
            );
            (ToolProblem::Refused, text)
        }
        BrowserError::NoPage => (
            ToolProblem::WorkFailed,
            "The app has no window. It may still be starting, or may have ended: look at its job. A window is found only when \
             run_app started the program itself, such as Shop.app/Contents/MacOS/Shop, and not through open."
                .into(),
        ),
        BrowserError::Failed(why) => (ToolProblem::WorkFailed, why),
    };
    failed(problem, text)
}
