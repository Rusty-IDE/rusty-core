//! What a description of a technology can hold.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::project::CheckKind;

/// Describes how projects of one technology are found and checked.
///
/// Wherever a description says `when`, it lists files of the project folder and words of the files in `found_by`. One of
/// them is enough. A name with `/` at its end is a folder.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Technology {
    /// Its name.
    pub name: String,
    /// The files that show it, such as `Cargo.toml` or `*.csproj`.
    pub found_by: Vec<String>,
    /// Finds out whether the code is correct.
    compile: Option<Choices>,
    /// Finds out whether it follows the rules.
    lint: Option<Choices>,
    /// Runs the tests.
    test: Option<Choices>,
    /// Builds the product.
    build: Option<Choices>,
    /// Finds out whether the code is formatted.
    format: Option<Choices>,
    /// Corrects what the lint program can.
    fix_lint: Option<Choices>,
    /// Formats the code.
    fix_format: Option<Choices>,
    /// Gets what the project depends on.
    install: Option<Choices>,
    /// Where the project names its own commands. These win over the ones above.
    pub tasks: Option<Tasks>,
    /// Programs to use in place of others. The first that fits is taken.
    pub program: Vec<Replacement>,
    /// How to run one test. The first whose runner is used is taken.
    pub one_test: Vec<OneTest>,
    /// For a technology where one project can consist of several.
    pub whole: Option<Whole>,
    /// When its checks belong to the project in the folder above.
    pub joins_parent_when: Vec<String>,
    /// Only used for checks that no other technology of the folder has.
    pub only_fills_gaps: bool,
}

/// A command, or several to choose from.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Choices {
    /// Always this one.
    One(Vec<String>),
    /// The first that fits.
    FirstOf(Vec<Choice>),
}

/// A command for some projects.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// Always when empty.
    #[serde(default)]
    pub when: Vec<String>,
    /// The command. `{all}` stands for what [`Whole::all`] says.
    pub run: Vec<String>,
}

/// Commands that a project names itself.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tasks {
    /// How the file lists them.
    pub list: TaskList,
    /// Runs the task `{task}`.
    pub run: Vec<String>,
}

/// How a file lists its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskList {
    /// JSON with `scripts`.
    Scripts,
    /// JSON with `tasks`.
    Tasks,
    /// The targets of a Makefile.
    Make,
    /// The recipes of a justfile.
    Just,
    /// The tasks of a Taskfile.
    Taskfile,
}

/// Another program to use, such as the wrapper that comes with a project.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replacement {
    /// The program to replace.
    pub name: String,
    /// When to do it.
    pub when: Vec<String>,
    /// Files that also count in any folder above, such as the lock file of a workspace.
    #[serde(default)]
    pub when_above: Vec<String>,
    /// What to put in its place.
    #[serde(rename = "use")]
    pub words: Vec<String>,
}

/// How a project that consists of several is checked.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Whole {
    /// When projects of this technology in folders below belong to this one.
    pub when: Vec<String>,
    /// What `{all}` in a command stands for. It is left out in a project without parts, and for one part.
    #[serde(default)]
    pub all: Vec<String>,
    /// Added to check only the part `{part}`. When empty, the command runs in the folder of the part.
    #[serde(default)]
    pub part: Vec<String>,
    /// The list in the file that names folders which do not belong to it.
    pub leaves_out: Option<String>,
}

/// How a test program runs only some tests. Everything is added to the command that runs all.
///
/// `{file}` is the test file, `{stem}` its name without folder and ending, `{name}` the name of the test, and
/// `{pattern}` the same for a program that takes a regular expression.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct OneTest {
    /// The test program, when the project can have different ones. It must be in the command or script.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    /// The test files it takes, such as `*_test.go`. Leave it out when it takes any. After a pattern that takes too
    /// many, one with `!` in front takes some out again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Added to run one file, such as `["{file}"]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub file: Vec<String>,
    /// Added to run tests with a name, such as `["--filter", "{name}"]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub name: Vec<String>,
    /// Added for a name in a file, when it is not simply both.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub both: Vec<String>,
    /// Added to every test command, for a program that would otherwise wait for changes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub always: Vec<String>,
    /// Run it in the folder of the file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_its_folder: bool,
}

impl Technology {
    /// The command for a check.
    pub fn choices(&self, kind: CheckKind) -> Option<&Choices> {
        match kind {
            CheckKind::Compile => self.compile.as_ref(),
            CheckKind::Lint => self.lint.as_ref(),
            CheckKind::Test => self.test.as_ref(),
            CheckKind::Build => self.build.as_ref(),
            CheckKind::Format => self.format.as_ref(),
            CheckKind::FixLint => self.fix_lint.as_ref(),
            CheckKind::FixFormat => self.fix_format.as_ref(),
            CheckKind::Install => self.install.as_ref(),
        }
    }
}
