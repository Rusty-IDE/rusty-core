//! The case file of an investigation: claims, and what was seen that speaks for or against them.
//!
//! A case is a folder `.rusty/investigations/<id>`. `case.json` holds everything, `case.md` the same for people, and
//! `evidence` long outputs. The app's page reads these files, and so did the old core, so their form must stay.
//!
//! `case.rs` is what a case holds, `steps.rs` is what can be done to it and the rules for that, `cases.rs` keeps cases
//! on the disk, and `case_text.rs` writes them for the model and for people.
//!
//! Why there are rules: of 22 recorded claims only one was found wrong, which says more about how they were tested than
//! about the claims. So a claim has to say what would prove it wrong, and one about behaviour needs something that ran.
//!
//! Known weaknesses: the rules see that evidence was written down, not that it is true. Two chats that work on one case
//! at the same time overwrite each other.

mod case;
mod case_file;
mod case_text;
mod cases;
mod steps;
#[cfg(test)]
mod tests;

pub use case_file::CaseFile;
