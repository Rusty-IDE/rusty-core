//! Keeps chats, runs and leases on disk.
//!
//! # What it does
//! One SQLite file for each project, `.rusty/chats/chats.db`. [`Database`] implements every store the core needs, one
//! file for each of them. [`IdeChats`] reads the chats the IDE saved before.
//!
//! # State it owns
//! The file, and one connection to it.
//!
//! # Why it is built this way
//! Everything about a chat is in one file, so it is saved, moved and deleted as a whole. The tables are in `tables.sql`
//! and made to be read by people too: what is often asked about a run has its own column.
//!
//! `.rusty` always holds the main copy. A user will be able to connect a database of their own that receives a second one,
//! to look at all chats together. The tables are ready for that, see `tables.sql`; sending is not built.
//!
//! # What we rejected
//! - One file for each chat. Listing them means reading all of them, and two windows can overwrite each other.
//! - Saving every input of a model. The IDE did, and one run took a gigabyte. The build report and the entries say the same.
//! - A second store in memory for tests. It could behave differently; SQLite works in memory too.
//!
//! # Known weaknesses
//! - All work on the file takes turns. A run saves little at a time, so nobody waits long.
//! - Chats hold code and what commands printed, unencrypted. Only the user's account can read the file.

mod conversations;
mod database;
mod delete_chat;
mod events;
mod leases;
mod load_chat;
mod old_chats;
mod run_list;
mod run_summary;
#[cfg(test)]
mod tests;

pub use database::Database;
pub use old_chats::IdeChats;
