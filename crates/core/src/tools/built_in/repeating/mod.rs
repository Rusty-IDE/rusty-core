//! Running the same thing many times.
//!
//! It answers two questions that one run cannot: how often something fails, and which of two ways is faster. `repeat.rs` is
//! the tool, and `runs.rs` says what the runs of one command show.
//!
//! Known weaknesses: the runs follow each other, so a mistake that needs a busy computer may not show. Two failures count as
//! the same only when they print the same apart from numbers.

mod repeat;
mod runs;
#[cfg(test)]
mod tests;

pub use repeat::Repeat;
