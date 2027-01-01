//! Asks the user before their mouse is used.

use std::sync::Arc;

use async_trait::async_trait;

use super::{AppProcess, ByHand, Desktop, HandStep, MouseClick, Spot};
use crate::{
    protocol::{Action, Approval, ApprovalRequest, Approver, Picture, Risk, RunScope},
    tools::{Act, BrowserError, PageTree, PictureOf},
};

/// Wraps the real windows. Tools get only this, so none can take the mouse without a yes.
///
/// Nobody is asked about pressing controls directly, because that only reaches an app whose command the user allowed. The mouse
/// is asked about each time, and that cannot be allowed for the session.
pub struct AskingDesktop {
    real: Arc<dyn Desktop>,
    approver: Arc<dyn Approver>,
}

impl AskingDesktop {
    /// Asks this approver before the mouse is used.
    pub fn new(real: Arc<dyn Desktop>, approver: Arc<dyn Approver>) -> Self {
        Self { real, approver }
    }
}

#[async_trait]
impl Desktop for AskingDesktop {
    async fn look(&self, app: AppProcess) -> Result<PageTree, BrowserError> {
        self.real.look(app).await
    }

    async fn act(&self, app: AppProcess, act: Act) -> Result<(), BrowserError> {
        self.real.act(app, act).await
    }

    async fn picture(&self, app: AppProcess, of: PictureOf) -> Result<Picture, BrowserError> {
        self.real.picture(app, of).await
    }

    async fn by_hand(
        &self,
        app: AppProcess,
        work: ByHand,
        scope: &RunScope,
    ) -> Result<(), BrowserError> {
        let request = ApprovalRequest {
            call: scope.call.clone(),
            action: Action::UseMouse {
                app: work.app.clone(),
                why: work.why.clone(),
                steps: work.steps.iter().map(HandStep::in_words).collect(),
            },
            risk: Risk::Elevated,
            grant: None,
        };
        let approval = self.approver.approve(request, scope).await;
        if scope.cancel.is_cancelled() {
            return Err(BrowserError::Cancelled);
        }
        match approval {
            Approval::Once | Approval::ForSession => self.real.by_hand(app, work, scope).await,
            Approval::Refused(why) => Err(BrowserError::Refused(why)),
        }
    }
}

impl HandStep {
    /// What it does, for the user.
    pub fn in_words(&self) -> String {
        match self {
            Self::Click { at, how } => {
                let how = match how {
                    MouseClick::Once => "click",
                    MouseClick::Twice => "double-click",
                    MouseClick::Right => "right-click",
                };
                format!("{how} {}", at.in_words())
            }
            Self::Drag { from, to } => {
                format!("drag from {} to {}", from.in_words(), to.in_words())
            }
            Self::Scroll { at, lines } => format!("scroll {lines} lines {}", at.in_words()),
            Self::Type(text) => format!("type {text:?}"),
            Self::Press(key) => format!("press {key}"),
        }
    }
}

impl Spot {
    fn in_words(&self) -> String {
        match self {
            Self::Element { name, .. } => format!("on {name}"),
            Self::OnPicture { x, y } => format!("at {x:.0}, {y:.0}"),
        }
    }
}
