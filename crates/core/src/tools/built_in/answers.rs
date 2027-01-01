//! What the model reads when a file cannot be used, and how it is told versions.

use crate::{
    protocol::{FileVersion, ToolOutcome, ToolProblem, WorkspacePath},
    tools::FileError,
};

/// How much of a version the model sees. Enough to tell versions of one file apart, and short enough to copy.
const VERSION_LENGTH: usize = 8;

/// The version as the model sees it.
pub(super) fn short(version: &FileVersion) -> &str {
    version.0.get(..VERSION_LENGTH).unwrap_or(&version.0)
}

/// A call that failed because of one file or folder.
pub(super) fn file_failed(path: &WorkspacePath, error: &FileError) -> ToolOutcome {
    let problem = match error {
        FileError::Cancelled => return ToolOutcome::Stopped { facts: Vec::new() },
        FileError::OutOfDate => ToolProblem::OutOfDate,
        FileError::Unavailable(_) => ToolProblem::WorkFailed,
        FileError::NotAllowed(_) => ToolProblem::Refused,
        FileError::NotFound
        | FileError::Outside
        | FileError::BelongsToGit
        | FileError::NotText
        | FileError::TooLarge
        | FileError::BadPattern(_)
        | FileError::Library(_) => ToolProblem::BadArguments,
    };
    ToolOutcome::Failed {
        problem,
        text: file_problem(path, error),
        facts: Vec::new(),
    }
}

/// What is wrong with a file, and what to do next.
pub(super) fn file_problem(path: &WorkspacePath, error: &FileError) -> String {
    let next = match error {
        FileError::Library(why) => return why.clone(),
        FileError::NotFound => "Find the right path with list_files.",
        FileError::OutOfDate => "Read it again: it changed, or it exists already.",
        FileError::Outside => "Only files inside the workspace can be used.",
        FileError::BelongsToGit => "Use git commands instead.",
        FileError::NotAllowed(_) => {
            "Change only the parts that matter and keep the rest, or ask what they want."
        }
        FileError::NotText => "Only text files can be used.",
        FileError::TooLarge => "Use search_codebase with this path to find the lines you need.",
        FileError::BadPattern(_) => "Correct the pattern, for example *.rs or src/**/*.ts.",
        FileError::Cancelled | FileError::Unavailable(_) => "Look at the path with list_files.",
    };
    format!("{}: {error}. {next}", path.as_str())
}
