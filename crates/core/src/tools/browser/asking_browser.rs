//! Asks the user before a page is opened.

use std::sync::Arc;

use async_trait::async_trait;

use super::{Act, Browser, BrowserError, LogLine, NewPage, PageTree, PictureOf, Reading, ServedBy};
use crate::protocol::{
    Action, Approval, ApprovalRequest, Approver, Grant, PageView, Picture, Risk, RunScope,
};

/// Wraps the real browser. Tools get only this, so none can open a page without it.
///
/// Nobody is asked about the app that this run started, because the user has allowed its command. For any other program on
/// this computer the user is asked each time a page of it is opened, unless they allowed its port for the session. What is
/// then done on the page needs no further yes.
pub struct AskingBrowser {
    real: Arc<dyn Browser>,
    approver: Arc<dyn Approver>,
}

impl AskingBrowser {
    /// Asks this approver before opening pages in this browser.
    pub fn new(real: Arc<dyn Browser>, approver: Arc<dyn Approver>) -> Self {
        Self { real, approver }
    }

    async fn ask(&self, page: &NewPage, scope: &RunScope) -> Result<(), BrowserError> {
        let request = ApprovalRequest {
            call: scope.call.clone(),
            action: Action::OpenPage {
                address: page.address.to_string(),
            },
            risk: Risk::Elevated,
            grant: Some(Grant::LocalPort(page.address.port())),
        };
        let approval = self.approver.approve(request, scope).await;
        if scope.cancel.is_cancelled() {
            return Err(BrowserError::Cancelled);
        }
        match approval {
            Approval::Once | Approval::ForSession => Ok(()),
            Approval::Refused(why) => Err(BrowserError::Refused(why)),
        }
    }
}

#[async_trait]
impl Browser for AskingBrowser {
    async fn open(&self, page: NewPage, scope: &RunScope) -> Result<(), BrowserError> {
        match page.served_by {
            ServedBy::ThisRun => {}
            ServedBy::SomebodyElse => self.ask(&page, scope).await?,
        }
        self.real.open(page, scope).await
    }

    async fn look(&self) -> Result<PageTree, BrowserError> {
        self.real.look().await
    }

    async fn act(&self, act: Act) -> Result<(), BrowserError> {
        self.real.act(act).await
    }

    async fn read(&self, what: Reading) -> Result<String, BrowserError> {
        self.real.read(what).await
    }

    async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError> {
        self.real.picture(of).await
    }

    async fn view(&self) -> Result<PageView, BrowserError> {
        self.real.view().await
    }

    fn log(&self, after: u64) -> Vec<LogLine> {
        self.real.log(after)
    }
}
