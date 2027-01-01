//! The windows of desktop apps, and asking the user before their mouse is used.
//!
//! Tools see only [`Desktop`]. `asking_desktop.rs` asks. How a system shows and presses its windows belongs to the app around the
//! core, which gives it to [`WorkspaceFolder::desktop`](crate::tools::WorkspaceFolder::desktop).
//!
//! There are two ways to use a window. Controls are pressed directly, as a screen reader does, and the user can go on working
//! meanwhile. What draws itself and tells nothing about its controls needs the real mouse, which then is not the user's
//! for a moment. So that way is asked about every time, and Auto mode can never agree to it.

mod asking_desktop;
mod interface;

pub use asking_desktop::AskingDesktop;
pub use interface::{AppProcess, ByHand, Desktop, HandStep, MouseClick, Spot};
