//! What the model sees.
//!
//! # What it does
//! Chooses, orders, stores and shortens everything the model reads, and reports how it did that. The loop
//! reaches it only through [`ConversationContext`](crate::protocol::ConversationContext). Start reading at
//! [`Chat::next_input`](Chat), which builds the input in five steps.
//!
//! # State it owns
//! The conversation: every entry, every compaction, and the user's edits of prompt parts. Also the limits it learned
//! from providers, until the app closes.
//!
//! # Why it is built this way
//! One owner means one answer to "what did the model see, and why?".
//!
//! Saved entries never change. What the model sees is worked out from them each time, so an undone attempt or a bad
//! summary can always be taken back, and the user can always read everything. Pins are read again for every input.
//!
//! # What we rejected
//! - A summary prepared in the background. In 269 saved runs no chat was ever shortened, so it is not worth its
//!   difficulty. The run waits instead.
//! - Taking out old copies of files all the time. It breaks the provider's cache, which saves more. It is done only when
//!   the chat has to be shortened anyway. Instead, a new result that repeats an old one only points to it, see
//!   `conversation/repeats.rs`.
//! - Finishing the context before the gatekeeper decides. It could mention tools that are then refused.
//! - Ending the run when the window is full. Its commands and sub-agents would have to move to a new run.
//! - Saving the task list and explored files on their own. They could disagree with the conversation.
//! - Logic in the XML files. They would become a second programming language.
//!
//! # Known weaknesses
//! - What was added since the last reply is only estimated.
//! - The run waits while a summary is written.
//! - Pinned messages take up room for ever. When they do not fit, the run ends and says so.
//! - Every summary loses detail.
//! - Tool results stay in the conversation between messages, so it fills up sooner than before.
//! - Personal edits can make a problem hard to reproduce, so the build report shows them.

mod chat;
pub mod compaction;
pub mod compose;
pub mod conversation;
mod cut;
pub mod parts;

pub use chat::{Chat, Contexts, OpenChat};
pub(crate) use cut::cut_middle;

#[cfg(test)]
mod tests;
