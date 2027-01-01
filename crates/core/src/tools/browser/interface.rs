//! A browser, as tools see it.

use async_trait::async_trait;

use super::PageAddress;
use crate::protocol::{PageView, Picture, Reason, RunScope};

/// One page in a browser, for one run.
///
/// Every implementation must:
/// - keep every page on ports that were opened with [`open`](Self::open), and say in the log what it held back;
/// - use none of the user's own sign-ins, and change nothing in their browser;
/// - return from `open` and `act` only when the page has settled, or after a time limit;
/// - close the browser when it is dropped.
///
/// Implementations: `Chrome`, `AskingBrowser` around it, and a made-up one for tests. Tools always receive `AskingBrowser`.
#[async_trait]
pub trait Browser: Send + Sync {
    /// Opens a page in place of the one before. Starts the browser when it is not running.
    async fn open(&self, page: NewPage, scope: &RunScope) -> Result<(), BrowserError>;

    /// What is on the page now.
    async fn look(&self) -> Result<PageTree, BrowserError>;

    /// Does what a user could do.
    async fn act(&self, act: Act) -> Result<(), BrowserError>;

    /// Reads something in words.
    async fn read(&self, what: Reading) -> Result<String, BrowserError>;

    /// Takes a picture of what can be seen now. It is small enough for every model that sees.
    async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError>;

    /// Shows the page to the user from now on, also when another one is opened.
    async fn view(&self) -> Result<PageView, BrowserError>;

    /// What happened after the line with this number. 0 gives everything that is kept.
    fn log(&self, after: u64) -> Vec<LogLine>;
}

/// A page to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPage {
    /// Where it is.
    pub address: PageAddress,
    /// Whose it is.
    pub served_by: ServedBy,
    /// How it is shown.
    pub showing: Showing,
}

/// Who started the app that has a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServedBy {
    /// This run, and the user allowed the command.
    ThisRun,
    /// Somebody else, so the user has to be asked.
    SomebodyElse,
}

/// How a page is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Showing {
    /// The width in pixels of the page.
    pub width: u32,
    /// The height.
    pub height: u32,
    /// Whether the page is told that the user prefers dark colours.
    pub dark: bool,
}

/// Names an element for as long as its document is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementId(pub u64);

/// What is on a page, as a screen reader tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageTree {
    /// Where the page is now.
    pub address: String,
    /// Its title.
    pub title: String,
    /// Changes when another document is loaded. An [`ElementId`] means nothing in another one.
    pub document: String,
    /// What is on it.
    pub nodes: Vec<PageNode>,
}

/// Something on a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageNode {
    /// Its element. `None` for what only the browser draws.
    pub element: Option<ElementId>,
    /// What it is, such as `button`, or `text`.
    pub role: String,
    /// What it is called, or the text itself.
    pub name: String,
    /// What is typed or chosen in it.
    pub value: Option<String>,
    /// How it is now.
    pub states: Vec<ElementState>,
    /// Whether a user can do something with it.
    pub usable: bool,
    /// What is inside it.
    pub children: Vec<PageNode>,
}

/// How an element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementState {
    /// It cannot be used.
    Disabled,
    /// It is ticked.
    Checked,
    /// It could be ticked and is not.
    Unchecked,
    /// Some of what it stands for is ticked.
    PartlyChecked,
    /// What belongs to it is shown.
    Expanded,
    /// What belongs to it is hidden.
    Collapsed,
    /// It is the chosen one.
    Selected,
    /// It is switched on.
    Pressed,
    /// It has to be filled in.
    Required,
    /// What is in it is wrong.
    Invalid,
    /// It gets what is typed.
    Focused,
}

/// Something a user could do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Click it. Fails when it is disabled, or something lies over it.
    Click(ElementId),
    /// Move the mouse over it.
    Hover(ElementId),
    /// Put this text in the place of what is in it.
    Type {
        /// The field.
        into: ElementId,
        /// The text.
        text: String,
    },
    /// Press a key, such as `Enter` or `Control+a`.
    Press {
        /// The key.
        key: String,
        /// What gets it. What has the focus when left out.
        on: Option<ElementId>,
    },
    /// Choose from a list, by what the user reads.
    Choose {
        /// The list.
        from: ElementId,
        /// The option.
        option: String,
    },
    /// Scroll until it can be seen.
    ScrollTo(ElementId),
    /// Scroll down by so many pixels, or up when it is less than 0.
    ScrollBy(i32),
    /// From now on, answer with yes or no when the page asks something in a dialog.
    AnswerDialogs {
        /// Whether to say yes.
        yes: bool,
    },
}

/// Something to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// All the text that can be seen.
    Text,
    /// The size, place, colours and attributes of an element.
    Element(ElementId),
}

/// What is on a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureOf {
    /// The part of the page that fits into the window.
    Window,
    /// An element and a little around it. The page is scrolled to it first. Small ones are enlarged.
    Element(ElementId),
}

/// Something that happened on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// Goes up by one with each line.
    pub number: u64,
    /// What kind of thing.
    pub kind: LogKind,
    /// What, in words.
    pub text: String,
}

/// What kind of thing happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    /// The page printed it in the console.
    Message,
    /// The same as an error, or a script broke.
    Error,
    /// A request was answered.
    Request,
    /// A request failed, or was answered with an error.
    FailedRequest,
    /// The browser did something by itself, such as answering a dialog or holding a page back.
    Notice,
}

/// The browser did not do it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BrowserError {
    /// The user refused the page. The tool must not try another way.
    #[error("the page was refused")]
    Refused(Option<Reason>),
    /// No page is open, or the browser was closed.
    #[error("no page is open")]
    NoPage,
    /// It did not work. The text is for the model.
    #[error("{0}")]
    Failed(String),
    /// The run was cancelled.
    #[error("cancelled")]
    Cancelled,
}
