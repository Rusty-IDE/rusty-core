//! The agent core: how a request becomes finished work.
//!
//! Read the modules in the order a message meets them:
//!
//! 1. [`front_door`]: an app builds the core and starts a run.
//! 2. [`recipe`]: says what is wanted.
//! 3. [`gate`]: the gatekeeper lets the request in or not, and writes down what the run may do.
//! 4. [`session`]: makes sure only one run uses the conversation. `front_door/start_run.rs` shows steps 2 to 5 in
//!    order.
//! 5. [`run`]: the loop, in five steps.
//! 6. [`context`]: decides what the model sees. [`skills`] finds instructions for one kind of work.
//! 7. [`models`]: asks the model.
//! 8. [`tools`]: does what the model asks for.
//! 9. [`web`]: searches and reads the web, as two more tools.
//! 10. [`analysis`]: asks the app what it knows about the project, as three more tools.
//! 11. [`mcp`]: connects to outside programs that offer more tools.
//! 12. [`workflows`]: work that is repeated, with steps the core makes sure of.
//! 13. [`goals`]: work that goes on until a reviewer says that it is done.
//! 14. [`specs`]: changes that are written down before they are built.
//! 15. [`storage`]: keeps chats and runs on disk.
//!
//! [`protocol`] holds the data and interfaces they share.
//!
//! The design is in `CORE_REDESIGN.md`, and the interfaces and coding standards are in `CORE_INTERFACES.md`.

pub mod analysis;
pub mod context;
pub mod deciding;
mod encryption;
pub mod front_door;
pub mod gate;
pub mod goals;
pub mod mcp;
pub mod models;
pub mod protocol;
pub mod recipe;
pub mod run;
pub mod session;
pub mod skills;
pub mod specs;
pub mod storage;
#[cfg(test)]
mod test_support;
pub mod tools;
pub mod web;
pub mod workflows;
