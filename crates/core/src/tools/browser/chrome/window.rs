//! The one page of a running Chrome.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use serde_json::{json, Value};

use super::{
    events::{heard, only_documents},
    live::{self, Live},
    program::Running,
    tree::nodes_of,
    watched::Watched,
    wire::Wire,
};
use crate::protocol::PageView;
use crate::tools::{Act, BrowserError, NewPage, PageNode, PageTree, Reading, Showing};

/// How long a page may take to load. Many apps are compiled when their first page is opened.
const LONGEST_LOAD: Duration = Duration::from_secs(60);

/// How long the page may be busy after something was done. Some never stop loading.
const LONGEST_REACTION: Duration = Duration::from_secs(5);

/// A Chrome that runs, and its page. Chrome ends when this is dropped.
pub struct Window {
    wire: Wire,
    /// The name of the page in every command for it.
    session: String,
    pub(super) watched: Arc<Watched>,
    showing: Mutex<Showing>,
    /// How the page looks, until Chrome is gone.
    pub view: PageView,
    /// Is dropped after the wire, so that Chrome can end by itself before it is stopped.
    _running: Running,
}

impl Window {
    /// Takes over the empty page that Chrome begins with.
    pub async fn new(mut running: Running, watched: Arc<Watched>) -> Result<Self, BrowserError> {
        let (output, input) = running.pipes().ok_or(BrowserError::NoPage)?;
        let hears = watched.clone();
        let (live, frames) = Live::new();
        let wire = Wire::new(output, input, move |happened| match live.take(happened) {
            Ok(reaction) => vec![reaction],
            Err(other) => heard(other, &hears),
        });
        let all = wire.ask("Target.getTargets", json!({}), None).await?;
        let mut all = all["targetInfos"].as_array().into_iter().flatten();
        let page = all.find(|target| target["type"] == "page");
        let page = page.map(|page| page["targetId"].clone());
        let page = page.ok_or_else(|| BrowserError::Failed("The browser has no page.".into()))?;
        watched.state().target = page.as_str().map(str::to_owned);
        let attach = json!({ "targetId": page, "flatten": true });
        let attached = wire.ask("Target.attachToTarget", attach, None).await?;
        let others = json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true });
        wire.ask("Target.setAutoAttach", others, None).await?;
        let nothing = json!({ "behavior": "deny" });
        wire.ask("Browser.setDownloadBehavior", nothing, None)
            .await?;
        let window = Self {
            wire,
            session: attached["sessionId"].as_str().unwrap_or_default().into(),
            watched,
            showing: Mutex::new(Showing {
                width: 0,
                height: 0,
                dark: false,
            }),
            view: PageView::new(frames),
            _running: running,
        };
        window.follow().await?;
        Ok(window)
    }

    /// Asks Chrome to tell what happens on the page and how it looks, and to wait before it loads a document.
    async fn follow(&self) -> Result<(), BrowserError> {
        for what in [
            "Page.enable",
            "Runtime.enable",
            "Log.enable",
            "Network.enable",
        ] {
            self.ask(what, json!({})).await?;
        }
        self.ask("Fetch.enable", only_documents()).await?;
        let live = self.ask("Page.startScreencast", live::wanted()).await;
        live.map(drop)
    }

    /// Sends a command for the page.
    pub(super) async fn ask(&self, command: &str, with: Value) -> Result<Value, BrowserError> {
        self.wire.ask(command, with, Some(&self.session)).await
    }

    pub(super) fn showing(&self) -> Showing {
        *self.showing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens a page, and waits until it has settled.
    pub async fn go(&self, page: &NewPage) -> Result<(), BrowserError> {
        self.show(page.showing).await?;
        self.watched.state().ports.insert(page.address.port());
        let address = page.address.to_string();
        let answer = self.ask("Page.navigate", json!({ "url": address })).await?;
        if let Some(why) = answer["errorText"].as_str().filter(|why| !why.is_empty()) {
            let text = format!("{address} could not be opened: {why}.");
            return Err(BrowserError::Failed(text));
        }
        self.watched.settled(LONGEST_LOAD).await;
        Ok(())
    }

    async fn show(&self, showing: Showing) -> Result<(), BrowserError> {
        let size = json!({
            "width": showing.width,
            "height": showing.height,
            "deviceScaleFactor": 0,
            "mobile": false,
        });
        self.ask("Emulation.setDeviceMetricsOverride", size).await?;
        let colours = if showing.dark { "dark" } else { "light" };
        let media = json!({ "features": [{ "name": "prefers-color-scheme", "value": colours }] });
        self.ask("Emulation.setEmulatedMedia", media).await?;
        *self.showing.lock().unwrap_or_else(PoisonError::into_inner) = showing;
        Ok(())
    }

    /// Does something, and waits until the page has settled.
    pub async fn act_and_wait(&self, act: Act) -> Result<(), BrowserError> {
        let acted = self.act(act).await;
        self.watched.settled(LONGEST_REACTION).await;
        acted
    }

    /// Closes the page as a user does who closes the window. On a Mac, Chrome goes on without one.
    #[cfg(test)]
    pub async fn close(&self) {
        let target = self.watched.state().target.clone();
        let with = json!({ "targetId": target });
        let closed = self.wire.ask("Target.closeTarget", with, None).await;
        closed.expect("the test's opened Chrome target should still be connected when closed");
    }

    /// The page and every frame in it.
    pub async fn look(&self) -> Result<PageTree, BrowserError> {
        let mut frames = self.ask("Page.getFrameTree", json!({})).await?;
        let frames = frames["frameTree"].take();
        let main = &frames["frame"];
        let mut nodes = self.in_frame(main).await?;
        let mut inner: Vec<&Value> = children(&frames).collect();
        while let Some(tree) = inner.pop() {
            inner.extend(children(tree));
            let frame = &tree["frame"];
            // A frame may be gone by now.
            let children = self.in_frame(frame).await.unwrap_or_default();
            if !children.is_empty() {
                nodes.push(PageNode {
                    role: "frame".into(),
                    name: word(&frame["url"]),
                    children,
                    ..PageNode::default()
                });
            }
        }
        Ok(PageTree {
            address: word(&main["url"]) + &word(&main["urlFragment"]),
            title: self.evaluate("document.title").await?,
            document: word(&main["loaderId"]),
            nodes,
        })
    }

    async fn in_frame(&self, frame: &Value) -> Result<Vec<PageNode>, BrowserError> {
        let with = json!({ "frameId": frame["id"] });
        let answer = self.ask("Accessibility.getFullAXTree", with).await?;
        Ok(nodes_of(&answer))
    }

    pub async fn read(&self, what: Reading) -> Result<String, BrowserError> {
        match what {
            Reading::Text => self.evaluate("document.body?.innerText ?? ''").await,
            Reading::Element(element) => self.describe(element).await,
        }
    }

    /// The text that one of our own expressions gives.
    pub(super) async fn evaluate(&self, expression: &'static str) -> Result<String, BrowserError> {
        let with = json!({ "expression": expression, "returnByValue": true });
        let answer = self.ask("Runtime.evaluate", with).await?;
        Ok(word(&answer["result"]["value"]))
    }
}

fn children(tree: &Value) -> impl Iterator<Item = &Value> {
    tree["childFrames"].as_array().into_iter().flatten()
}

fn word(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}
