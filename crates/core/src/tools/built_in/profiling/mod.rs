//! Seeing where a program spends its time and its memory.
//!
//! `profile.rs` is the tool. `profilers.toml` says for each language which profiler it uses and how its report is made, and
//! `profilers.rs` reads that. To add a language, add a part to the file.
//!
//! Every profiler belongs to its language or to the system, because Rusty brings none of its own.
//!
//! Known weaknesses: a program is measured from its start to its end, so a server has to be attached to with its own tools. A
//! program that only starts another one shows nothing. PHP has no part yet, because Xdebug writes files that need a viewer.

mod profile;
mod profilers;
#[cfg(test)]
mod tests;

pub use profile::Profile;
