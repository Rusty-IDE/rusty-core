//! Puts the model's input together, and explains it in the build report.
//!
//! The order is: base prompt, skill, tools, history. The facts for this run, such as the open file, are
//! read after the latest message of the user; `models/formats/said.rs` puts them there and says why.

mod fixed_parts;
mod learned_windows;
mod reports;
mod size;
mod work_notes;

pub(super) use fixed_parts::FixedParts;
pub use learned_windows::LearnedWindows;
pub(super) use reports::{build_report, compaction_report};
pub(super) use size::{size_of_history, size_of_item, size_of_text};
pub(super) use work_notes::work_notes;
