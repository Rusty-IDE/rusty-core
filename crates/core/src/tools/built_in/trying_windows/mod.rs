//! Using the windows of a desktop app that the run started, as its users do.
//!
//! `use_window.rs`, `look_at_window.rs` and `use_mouse.rs` are the tools. They share one window through `windows.rs`, which shows it
//! to the tools for pages as if it were one. So the outline, the short names, the steps and what the user follows are the same.
//!
//! Only an app that `run_app` started can be used, and the user allowed its command. Nothing else on the computer can be seen or
//! touched.
//!
//! The mouse is a tool of its own, so that it is chosen knowingly. It refuses what can be pressed directly.
//!
//! Known weaknesses: an app that was started through another program, such as `open`, does not belong to the run and is not found. An
//! app that draws everything itself has an almost empty outline, so it needs pictures and the mouse.

mod look_at_window;
#[cfg(test)]
mod tests;
mod use_mouse;
mod use_window;
mod windows;

pub use look_at_window::LookAtWindow;
pub use use_mouse::UseMouse;
pub use use_window::UseWindow;
pub use windows::Windows;
