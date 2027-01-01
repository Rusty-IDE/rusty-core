//! What the tests of these tools share.

use std::sync::Arc;

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::{net::TcpListener, sync::mpsc};

use super::super::{LookAtPage, OpenPage, Pages, UsePage};
use crate::{
    protocol::{
        AppTriedBy, CallId, Command, Fact, Jobs, LiveEvent, PageNews, Picture, RunScope,
        ToolOutcome, ToolProblem,
    },
    test_support::{run_scope, watched_run_scope},
    tools::{
        built_in::trying_apps::RunApp, BackgroundJobs, Browser, CommandError, CommandResult,
        Commands, Talk, TypedTool,
    },
};

/// An app that listens on the port in its first argument and answers nothing.
struct Listens;

#[async_trait]
impl Commands for Listens {
    async fn run(&self, _: Command, _: &RunScope) -> Result<CommandResult, CommandError> {
        panic!("an app stays open")
    }

    async fn talk(
        &self,
        command: Command,
        talk: Talk,
        scope: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        let address = format!("127.0.0.1:{}", command.arguments[0]);
        let _listener = TcpListener::bind(address).await.expect("the port is free");
        talk.printed.send_modify(|printed| printed.started = true);
        scope.cancel.cancelled().await;
        Err(CommandError::Cancelled)
    }
}

/// The three tools with one browser, and the one that starts apps.
pub struct Bench {
    run_app: RunApp,
    open: OpenPage,
    used: UsePage,
    look: LookAtPage,
    scope: RunScope,
}

impl Bench {
    pub fn new(browser: Arc<dyn Browser>) -> Self {
        let scope = run_scope();
        let (sender, _) = mpsc::channel(1);
        let jobs = BackgroundJobs::new(scope.clone(), sender, Default::default());
        let jobs: Arc<dyn Jobs> = Arc::new(jobs);
        let pages = Arc::new(Pages::new(browser, Arc::default(), AppTriedBy::Page));
        let run_app = RunApp::new(Arc::new(Listens), Arc::default(), jobs);
        Self {
            open: OpenPage::new(pages.clone(), run_app.apps()),
            run_app,
            used: UsePage(pages.clone()),
            look: LookAtPage(pages),
            scope,
        }
    }

    /// Starts an app on a free port, which is returned.
    pub async fn start_app(&self) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await;
        let address = listener.and_then(|listener| listener.local_addr());
        let port = address.expect("a port is free").port();
        let start = json!({ "program": "shop", "arguments": [port.to_string()], "port": port });
        let start = read(json!({ "start": start }));
        let started = self.run_app.run(start, &self.scope).await;
        assert_eq!(text(started).0, None);
        port
    }

    pub async fn open(&self, arguments: Value) -> String {
        text(self.open.run(read(arguments), &self.scope).await).1
    }

    /// Whether everything worked, and what the model reads.
    pub async fn steps(&self, arguments: Value) -> (Option<ToolProblem>, String) {
        text(self.used.run(read(arguments), &self.scope).await)
    }

    /// What the steps prove.
    pub async fn facts(&self, arguments: Value) -> Vec<Fact> {
        let outcome = self.used.run(read(arguments), &self.scope).await;
        outcome.facts().to_vec()
    }

    /// Opens a page and uses it. This is what the user is told meanwhile.
    pub async fn told(&self, page: Value, steps: Value) -> Vec<PageNews> {
        let (mut scope, mut live) = watched_run_scope();
        scope.call = Some(CallId("c1".into()));
        self.open.run(read(page), &scope).await;
        self.used.run(read(steps), &scope).await;
        let mut told = Vec::new();
        while let Ok(event) = live.try_recv() {
            if let LiveEvent::Page { news, .. } = event {
                told.push(news);
            }
        }
        told
    }

    /// What came of it, and the picture that the user sees meanwhile.
    pub async fn picture(&self, arguments: Value) -> (ToolOutcome, Option<Picture>) {
        let (mut scope, mut live) = watched_run_scope();
        scope.call = Some(CallId("c1".into()));
        let outcome = self.look.run(read(arguments), &scope).await;
        let mut shown = None;
        while let Ok(event) = live.try_recv() {
            if let LiveEvent::PictureTaken { picture, .. } = event {
                shown = Some(picture);
            }
        }
        (outcome, shown)
    }

    pub async fn look(&self, arguments: Value) -> String {
        text(self.look.run(read(arguments), &self.scope).await).1
    }
}

fn read<T: DeserializeOwned>(arguments: Value) -> T {
    serde_json::from_value(arguments).expect("they are correct")
}

fn text(outcome: ToolOutcome) -> (Option<ToolProblem>, String) {
    match outcome {
        ToolOutcome::Done { text, .. } => (None, text),
        ToolOutcome::Failed { text, problem, .. } => (Some(problem), text),
        ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
    }
}
