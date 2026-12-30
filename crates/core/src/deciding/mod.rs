//! Deciding between several ways to go on.
//!
//! # What it does
//! Gives a run the tool `decide`. The agent names the ways it sees, when each is right, and the facts it found. Another
//! model, a [`Decider`](crate::protocol::Decider), says which one fits, or that the facts are not enough. When it stays
//! unsure, the user decides.
//!
//! # State it owns
//! How often a run asked the same question.
//!
//! # Why it is built this way
//! - A model tends to take the first way it thought of, and finds reasons for it afterwards. Writing down when each way is
//!   right makes it look at the others, and somebody else compares them.
//! - Being unsure is an answer. It sends the agent back to look for what tells the ways apart, which is where most wrong
//!   decisions come from.
//! - The app sets how sure the decider has to be, because the user pays for a wrong decision.
//!
//! # What we rejected
//! - Letting it judge every tool call. It would slow down each step, and the agent works for the user and not for a judge.
//! - A separate form for yes and no. They are two ways like any other.
//!
//! # Known weaknesses
//! - It knows only what the agent wrote down. Facts that are wrong or left out make a wrong decision look sure.
//! - Whether an agent asks at all is up to the agent.

mod decide_tool;
mod decision_tools;
#[cfg(test)]
mod tests;

pub use decision_tools::DecisionTools;
