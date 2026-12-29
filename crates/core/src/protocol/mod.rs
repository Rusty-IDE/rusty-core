//! The shared language of the core: plain data, and the traits components use to reach each other.
//!
//! # What it does
//! Defines what a message, a tool call, a reply and an event look like, and the interfaces between
//! components. It performs no I/O.
//!
//! Each folder is named after the component that shares it. `basics` and `app` belong to all.
//!
//! # State it owns
//! None.
//!
//! # Why it is built this way
//! Every other component depends on this one and on as few others as possible. The loop can then use
//! context, tools and models without knowing how any of them work.
//!
//! # What we rejected
//! - Defining each interface beside its implementation. The loop would depend on every component.
//!
//! # Known weaknesses
//! - Anything shared ends up here, so it can become a dumping ground. A type used by one component
//!   belongs in that component.
//!
//! # Rules for every trait in this crate
//! 1. An async method stops soon after `cancel` fires and leaves nothing running.
//! 2. Errors are the component's own type. Outside text is detail, never used to decide.
//! 3. Nothing panics because of input from a user, model, file or provider.
//! 4. No secret appears in an error, event or log.
//! 5. An implementation may serve several runs at once, unless its method takes `&mut self`.

mod app;
mod basics;
mod context;
mod goals;
mod models;
mod run;
mod skills;
mod tools;
mod workflows;

pub use app::*;
pub use basics::*;
pub use context::*;
pub use goals::*;
pub use models::*;
pub use run::*;
pub use skills::*;
pub use tools::*;
pub use workflows::*;
