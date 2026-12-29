//! Skills: instructions for one kind of work, such as a refactoring.
//!
//! # What it does
//! Finds the skills of a project: the built-in ones, and those in its folder `.rusty/skills`. One skill is open at a time.
//! The user chooses one, and the model opens another with the tool `switch_skill` when the work changes, and goes back
//! when it is done.
//!
//! `ways_of_working.rs` reads in which order skills follow each other, from a file the user can change. The model reads it
//! before it begins, and with each skill it opens it reads what comes next.
//!
//! # State it owns
//! None. Which skill is open is worked out from the entries of the chat, see
//! [`ChatSkills`](crate::context::conversation::ChatSkills).
//!
//! # Why it is built this way
//! - The model reads only one line about each skill until it needs one.
//! - The instructions arrive as the answer of a tool. What came before stays as it was, so the provider's cache is kept.
//! - A skill can have tools that only its work needs. The model sees them once it is open, so it has fewer to choose from.
//!   They stay until a skill with other tools opens, because after every change of the tools the provider has to read the
//!   whole chat again.
//! - A skill holds no permissions. The mode decides about them, so switching can never allow more.
//!
//! # What we rejected
//! - Guides that a second model picks for each request. Every message had to wait and pay for that.
//! - Matching words of the request. Of 40 recorded guides, 33 were the same one, and none was found by its words.
//! - Skills that forbid tools. The user could not see why a tool was missing, and plan mode does the same.
//!
//! # Known weaknesses
//! - The model must notice that the work has changed. A weak one may forget to switch, or to go back.
//! - The order of skills is advice. A model can leave one out, and only a workflow could prevent that.
//! - A project's skill can hold any instructions, also bad ones from someone else. It cannot replace `build`, which is open
//!   without anyone choosing it.
//! - Only built-in skills can have tools of their own.

mod find_skills;
mod skill_file;
#[cfg(test)]
mod tests;
mod ways_of_working;

pub use find_skills::{find_skills, FoundSkills};
pub use ways_of_working::{after, USUAL_WAYS, WAYS_FILE};
