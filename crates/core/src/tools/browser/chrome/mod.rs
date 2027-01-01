//! The Chrome of the user, or a browser made from it, with an empty profile.
//!
//! `chrome.rs` is the [`Browser`](super::Browser). `program.rs` finds and starts it, `wire.rs` sends it commands, and
//! `window.rs` has its one page. `acting.rs` does what a user would do, with `keys.rs` and the scripts in `in_page.js`.
//! `events.rs` hears what happens, `watched.rs` remembers it, `live.rs` shows the page meanwhile, `tree.rs` reads what a screen reader would say, and
//! `picture.rs` takes pictures.
//!
//! The commands go through two pipes that only we and Chrome have. The usual way, a port, could be used by any program on this
//! computer. Chrome ends by itself when the pipes close, so it does not stay behind when the app crashes.

mod acting;
#[allow(clippy::module_inception, reason = "the file has the name of its type")]
mod chrome;
mod events;
mod keys;
mod live;
mod picture;
mod program;
mod tree;
mod watched;
mod window;
mod wire;

pub use chrome::Chrome;
#[cfg(test)]
pub(super) use {
    events::heard, keys::key, live::Live, picture::Part, tree::nodes_of, watched::Watched,
    wire::Happened, wire::Wire,
};
