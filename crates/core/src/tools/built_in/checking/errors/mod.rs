//! Reads what is wrong from the output of a check.
//!
//! `compilers.rs` and `test_programs.rs` know how common programs print an error. `anywhere.rs` knows none of them and
//! takes every place that looks like a file and a line; it is used when the others find nothing, and makes a new
//! language work without any code. `in_project.rs` keeps the errors whose file is in the project. `test_count.rs` reads
//! how many tests ran.
//!
//! None of this decides whether a check passed. When nothing is found, the model reads the output itself.

mod anywhere;
mod compilers;
mod in_project;
mod test_count;
mod test_programs;

pub use in_project::{in_project, Printed};
pub use test_count::{test_count, TestCount};

use anywhere::anywhere;
use compilers::from_compilers;
use test_programs::from_test_programs;

/// Something that is wrong in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file, as it was printed.
    pub file: String,
    /// The line, when it was printed.
    pub line: Option<u32>,
    /// What is wrong.
    pub message: String,
    /// Whether it only is a warning.
    pub is_warning: bool,
}

/// Everything that is wrong according to this output, errors first.
pub fn problems(output: &str) -> Vec<Problem> {
    let mut found = from_compilers(output);
    found.extend(from_test_programs(output));
    if found.is_empty() {
        found = anywhere(output);
    }
    let mut once = Vec::new();
    for problem in found {
        if !once.contains(&problem) {
            once.push(problem);
        }
    }
    once.sort_by_key(|problem| problem.is_warning);
    once
}
