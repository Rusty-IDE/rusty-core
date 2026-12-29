//! Reading a file: whole when it is short, and otherwise the lines that matter.
//!
//! `read_file.rs` is the tool. `smart_read.rs` asks a small model which lines matter, `named_code.rs` finds a
//! function by its name, and `line_range.rs` holds lines and fits them into a limit.

mod line_range;
mod named_code;
mod read_file;
mod smart_read;

pub(super) use line_range::{fit, LineRange};
pub use read_file::ReadFile;
