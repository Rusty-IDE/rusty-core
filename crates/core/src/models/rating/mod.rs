//! Ways to rate how hard the work of a request is, for Auto. Each is a [`WorkRater`](crate::protocol::WorkRater), and all are
//! optional.

mod jev;
#[cfg(test)]
mod tests;

pub use jev::Jev;
