//! The windows on this computer, as tools see them.

use async_trait::async_trait;

use crate::{
    protocol::{Picture, RunScope},
    tools::{Act, BrowserError, ElementId, PageTree, PictureOf},
};

/// An app that a run started, by the number of its first process. What that process started belongs to it, too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AppProcess(pub u32);

/// The windows of apps.
///
/// Every implementation must:
/// - see and touch only windows of the app it is asked about, and answer `NoPage` when that has none;
/// - leave the mouse, the keyboard and the window in front alone, except in [`by_hand`](Self::by_hand);
/// - say in words for the user what is missing when the system does not allow it, and never work around that;
/// - return from `act` and `by_hand` only when the window has settled, or after a time limit.
///
/// Implementations: one for each system, in the app around the core, [`AskingDesktop`](super::AskingDesktop) around it, and a made-up
/// one for tests. Tools always receive `AskingDesktop`.
#[async_trait]
pub trait Desktop: Send + Sync {
    /// What is in the windows of the app now.
    async fn look(&self, app: AppProcess) -> Result<PageTree, BrowserError>;

    /// Uses a control without the mouse. Fails when the control does not offer it.
    async fn act(&self, app: AppProcess, act: Act) -> Result<(), BrowserError>;

    /// Takes a picture of its front window, also when another one covers it.
    async fn picture(&self, app: AppProcess, of: PictureOf) -> Result<Picture, BrowserError>;

    /// Uses the real mouse and keyboard.
    ///
    /// It must check before every step that the app is what the mouse would hit, and end at once when the run is cancelled
    /// or the user presses Escape.
    async fn by_hand(
        &self,
        app: AppProcess,
        work: ByHand,
        scope: &RunScope,
    ) -> Result<(), BrowserError>;
}

/// What to do with the real mouse and keyboard.
#[derive(Debug, Clone, PartialEq)]
pub struct ByHand {
    /// The app, as the user knows it.
    pub app: String,
    /// Why it cannot be done without them, for the user.
    pub why: String,
    /// One after another.
    pub steps: Vec<HandStep>,
}

/// Something a hand does.
#[derive(Debug, Clone, PartialEq)]
pub enum HandStep {
    /// Click.
    Click {
        /// Where.
        at: Spot,
        /// How.
        how: MouseClick,
    },
    /// Hold the button down and move.
    Drag {
        /// Where the button goes down.
        from: Spot,
        /// Where it comes up.
        to: Spot,
    },
    /// Turn the wheel down by so many lines, or up when it is less than 0.
    Scroll {
        /// Where the mouse is meanwhile.
        at: Spot,
        /// How far.
        lines: i32,
    },
    /// Type this text into what has the focus.
    Type(String),
    /// Press a key, such as `Enter` or `Command+s`.
    Press(String),
}

/// How to click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseClick {
    /// Once.
    Once,
    /// Twice.
    Twice,
    /// Once with the right button.
    Right,
}

/// Where something is in a window.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// In the middle of this.
    Element {
        /// This one.
        id: ElementId,
        /// What it is called, for the user.
        name: String,
    },
    /// On a picture of the whole front window, counted from its top left corner.
    OnPicture {
        /// Pixels to the right.
        x: f64,
        /// Pixels down.
        y: f64,
    },
}
