//! A project and its checks.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::technology::OneTest;
use crate::protocol::{Command, CommandLimits, WorkspacePath};

/// A folder that can be checked by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Where it is.
    pub folder: WorkspacePath,
    /// What it is built with, such as `Cargo`.
    pub technologies: Vec<String>,
    /// Its checks. One kind can need several commands, as in a desktop app with a web and a Rust half.
    pub checks: Vec<Check>,
    /// The project whose checks cover this one too, such as the workspace of a crate.
    pub part_of: Option<WorkspacePath>,
}

/// What a check finds out, or puts in order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    /// Whether the code and its types are correct, without running it. The quickest.
    Compile,
    /// Whether the code follows the rules of the project.
    Lint,
    /// Whether the tests pass.
    Test,
    /// Whether the product can be built.
    Build,
    /// Whether the code is formatted. It says nothing about whether it works.
    Format,
    /// Corrects what the lint program can correct by itself.
    FixLint,
    /// Formats the code.
    FixFormat,
    /// Gets what the project depends on, in the versions it names.
    Install,
}

impl CheckKind {
    /// All of them, in the order they are shown.
    pub const ALL: [Self; 8] = [
        Self::Compile,
        Self::Lint,
        Self::Test,
        Self::Build,
        Self::Format,
        Self::FixLint,
        Self::FixFormat,
        Self::Install,
    ];

    /// The name the model uses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Compile => "compile",
            Self::Lint => "lint",
            Self::Test => "test",
            Self::Build => "build",
            Self::Format => "format",
            Self::FixLint => "fix_lint",
            Self::FixFormat => "fix_format",
            Self::Install => "install",
        }
    }

    /// Whether it says something about the code. The others change files, and their end says only that they worked.
    pub fn finds_out(self) -> bool {
        match self {
            Self::Compile | Self::Lint | Self::Test | Self::Build | Self::Format => true,
            Self::FixLint | Self::FixFormat | Self::Install => false,
        }
    }
}

/// One command that checks something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// What it finds out.
    pub kind: CheckKind,
    /// The program and its arguments.
    pub words: Vec<String>,
    /// Where it runs.
    pub folder: WorkspacePath,
    /// How it runs one test only. `None` when nobody knows.
    pub one_test: Option<OneTest>,
}

impl Check {
    /// The command to run.
    pub fn command(&self, limits: CommandLimits) -> Command {
        let mut words = self.words.iter().cloned();
        Command {
            program: words.next().unwrap_or_default(),
            arguments: words.collect(),
            folder: self.folder.clone(),
            limits: Some(limits),
        }
    }

    /// The command in one line.
    pub fn line(&self) -> String {
        self.words.join(" ")
    }
}
