//! Using the pages of an app in a browser, as its users do.
//!
//! `open_page.rs`, `use_page.rs` and `look_at_page.rs` are the tools, and share one page through `pages.rs`. `outline.rs` writes
//! a page as text, `numbers.rs` gives the
//! short names, `target.rs` finds what the model names on it, and `steps.rs` does what it wants, one step after another.
//!
//! The model reads what a screen reader would say, and sees a picture only when it asks for one. That is short, works with every model, and shows at
//! once when a button has no name. What can be used gets a short name such as `e3`, which it keeps for as long as its document
//! is open and which is never given to anything else.
//!
//! The tools need `RunCommands`, because clicking can change what the app has stored. So they are not there in plan mode, and a
//! helper does not get them by itself.
//!
//! A picture is part of the result, as `Fact::PictureTaken`. It is never taken by itself, because each costs as much as a long
//! file, and not every model can see.
//!
//! Known weaknesses: a picture shows only what is in the window, so a long page needs several. There is one window at a time.
//! Files cannot be chosen, and nothing can be dragged.

mod look_at_page;
mod numbers;
mod open_page;
mod outline;
mod pages;
mod steps;
mod target;
#[cfg(test)]
mod tests;
mod use_page;

pub use look_at_page::LookAtPage;
pub use open_page::OpenPage;
pub use pages::Pages;
pub use use_page::UsePage;
