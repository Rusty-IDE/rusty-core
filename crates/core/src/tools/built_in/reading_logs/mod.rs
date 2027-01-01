//! Reading large logs.
//!
//! `read_log.rs` is the tool. `entries.rs` puts lines together that belong to one entry, such as an error and its stack. `times.rs`
//! finds when it was written, and `groups.rs` puts entries together that say the same. The file is read piece by piece, so its
//! size does not matter.
//!
//! Known weaknesses: times are compared as the log writes them, so two time zones in one log are not put in order. In a log
//! without dates, the time limits do not see that a new day began.

mod entries;
mod groups;
mod read_log;
#[cfg(test)]
mod tests;
mod times;

pub use read_log::ReadLog;
