//! Looking into a compiled program without running it.
//!
//! `read_program_file.rs` is the tool. `overview.rs`, `lists.rs` and `code.rs` write its answers. `open_program.rs` turns a file of a Mac, Linux
//! or Windows into the same [`Program`](program::Program), with the help of `import_slots.rs` for what other libraries
//! give it. `instructions.rs` decodes the code, and `notes.rs` says in words what an instruction reaches.
//!
//! Everything happens in the app, with the libraries `object`, `iced-x86` and `yaxpeax-arm`. The old core started the
//! program `objdump` instead, which had to be installed and prints differently on each system.
//!
//! Known weaknesses: names of Rust and C++ functions are shown as the compiler wrote them. Code that is reached only through
//! a table or an address computed while it runs is not found, which includes the texts of most 32-bit Linux libraries. A 32-bit ARM program can be looked into, but not its
//! instructions.

mod code;
mod import_slots;
mod instructions;
mod lists;
mod notes;
mod open_program;
mod overview;
mod program;
mod read_program_file;
#[cfg(test)]
mod tests;

pub use read_program_file::ReadProgramFile;
