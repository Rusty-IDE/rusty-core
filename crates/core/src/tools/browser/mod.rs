//! A browser for trying the pages of an app, and asking the user first.
//!
//! Tools see only [`Browser`]. `asking_browser.rs` asks, `page_address.rs` says which pages there are to open, and `chrome`
//! is the real browser.
//!
//! Only pages on this computer can be opened. A page that leads anywhere else is held back, also when a click or an answer of
//! the app leads there. What a page loads for itself, such as a font, is not held back, because many apps need it.
//!
//! Why the Chrome that the user has: it shows pages as their users see them, and needs neither Node nor a download. It gets an
//! empty profile, so nobody is signed in anywhere.
//!
//! Known weaknesses: a Chrome of any version is used. A page whose script sends something to another computer is not stopped.

mod asking_browser;
mod chrome;
mod interface;
mod page_address;
#[cfg(test)]
mod tests;

pub use asking_browser::AskingBrowser;
pub use chrome::Chrome;
pub use interface::{
    Act, Browser, BrowserError, ElementId, ElementState, LogKind, LogLine, NewPage, PageNode,
    PageTree, PictureOf, Reading, ServedBy, Showing,
};
pub use page_address::PageAddress;
