//! The tool that teaches how a project is checked.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use super::projects::{projects_with, Known, OneTest, SAVED};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{Expected, FileChange, FileError, Files, ToolAbout, TypedTool},
};

/// What the file begins with.
const HEADER: &str = "# How the projects here are checked. Rusty reads this, and its agents add to it with save_checks.\n\n";

/// Saves the commands of a technology or a project.
///
/// Known weakness: comments in the file are lost when it is written again.
pub struct SaveChecks {
    files: Arc<dyn Files>,
}

/// How something is checked. A command is a list: the program and then its arguments, without a shell.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SavedChecks {
    /// What it is, such as `Zig`. A saved entry with this name is replaced.
    name: String,
    /// The files that show where it is, such as `["build.zig"]`, `["*.cabal"]`, or `["services/api/package.json"]` for
    /// one project only. The commands run in their folder.
    found_by: Vec<String>,
    /// Finds out whether the code is correct without running it. The quickest command that does.
    #[serde(skip_serializing_if = "Option::is_none")]
    compile: Option<Vec<String>>,
    /// Finds out whether the code follows the rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    lint: Option<Vec<String>>,
    /// Runs all tests once. It must end by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    test: Option<Vec<String>>,
    /// Builds the product.
    #[serde(skip_serializing_if = "Option::is_none")]
    build: Option<Vec<String>>,
    /// Finds out whether the code is formatted, without changing it.
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<Vec<String>>,
    /// Corrects what the lint program can correct by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    fix_lint: Option<Vec<String>>,
    /// Formats the code.
    #[serde(skip_serializing_if = "Option::is_none")]
    fix_format: Option<Vec<String>>,
    /// Gets what the project depends on, in the versions of its lock file.
    #[serde(skip_serializing_if = "Option::is_none")]
    install: Option<Vec<String>>,
    /// How to run only some tests, one entry for each test program. `{file}` stands for the test file, `{stem}` for its
    /// name without folder and ending, `{name}` for the name of the test, and `{pattern}` for that name in a regular
    /// expression.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    one_test: Vec<OneTest>,
}

impl SaveChecks {
    /// Saves into these files.
    pub fn new(files: Arc<dyn Files>) -> Self {
        Self { files }
    }

    /// Writes the entry. Returns where it applies, or a text about what is wrong.
    async fn save(&self, checks: &SavedChecks, scope: &RunScope) -> Result<ToolOutcome, String> {
        check(checks)?;
        let path = WorkspacePath::new(SAVED).map_err(|error| error.to_string())?;
        let (before, expected) = match self.files.read(&path).await {
            Ok(content) => (content.text, Expected::Version(content.version)),
            Err(FileError::NotFound) => (String::new(), Expected::Missing),
            Err(error) => return Err(format!("{SAVED}: {error}.")),
        };
        let text = with_entry(&before, checks)?;
        let used_in = self.used_in(&text, checks, scope).await?;
        let change = FileChange::Write {
            path,
            text,
            expected,
        };
        let facts = self.files.change(&[change], scope).await;
        let facts = facts.map_err(|refused| format!("{SAVED} was not written: {refused}."))?;
        Ok(ToolOutcome::Done {
            text: format!(
                "Saved in {SAVED}. It is used in: {}. Now call run_check for each command you saved. If one is wrong, \
                 save the entry again.",
                used_in.join(", ")
            ),
            facts,
        })
    }

    /// The projects that would use this entry of the file. Fails when there are none.
    async fn used_in(
        &self,
        text: &str,
        checks: &SavedChecks,
        scope: &RunScope,
    ) -> Result<Vec<String>, String> {
        let known = Known::with_saved(text)?;
        let named = checks.found_by.iter();
        let near: Vec<_> = named
            .filter_map(|path| WorkspacePath::new(path).ok())
            .collect();
        let projects = projects_with(&known, self.files.as_ref(), &near, scope).await?;
        let used_in: Vec<_> = projects
            .iter()
            .filter(|project| project.technologies.contains(&checks.name))
            .map(|project| project.folder.as_str().to_owned())
            .collect();
        if used_in.is_empty() {
            return Err(format!(
                "No file here fits found_by ({}), so nothing would use it.",
                checks.found_by.join(", ")
            ));
        }
        Ok(used_in)
    }
}

#[async_trait]
impl TypedTool for SaveChecks {
    type Arguments = SavedChecks;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("save_checks".into()),
            description: "Saves the commands that check a project, so that run_check knows them from now on, in every \
                          chat. For a language or framework run_check does not know, or a project that uses other \
                          commands than usual. Find the commands in the project or its documentation first; do not guess."
                .into(),
            access: vec![Access::ReadFiles, Access::WriteFiles],
            extra_access: Vec::new(),
            // It is quick, but writing can wait for the user.
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, checks: SavedChecks, scope: &RunScope) -> ToolOutcome {
        match self.save(&checks, scope).await {
            Ok(outcome) => outcome,
            Err(_) if scope.cancel.is_cancelled() => ToolOutcome::Stopped { facts: Vec::new() },
            Err(problem) => ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: format!("Nothing was saved. {problem}"),
                facts: Vec::new(),
            },
        }
    }
}

fn check(checks: &SavedChecks) -> Result<(), String> {
    let commands = [
        &checks.compile,
        &checks.lint,
        &checks.test,
        &checks.build,
        &checks.format,
        &checks.fix_lint,
        &checks.fix_format,
        &checks.install,
    ];
    let mut commands = commands.into_iter().flatten().peekable();
    if commands.peek().is_none() {
        return Err("Give at least one command.".into());
    }
    if commands.any(|words| {
        words
            .first()
            .is_none_or(|program| program.trim().is_empty() || program.contains(' '))
    }) {
        return Err("A command is a list whose first entry is only the program, such as [\"zig\", \"build\"].".into());
    }
    Ok(())
}

/// The file with this entry in place of one with the same name. Everything else in it stays.
fn with_entry(before: &str, checks: &SavedChecks) -> Result<String, String> {
    let mut file: Table = toml::from_str(before)
        .map_err(|error| format!("{SAVED} is not correct. Correct it first: {error}"))?;
    let entry = Value::try_from(checks).map_err(|error| error.to_string())?;
    let entries = file
        .entry("technology")
        .or_insert_with(|| Value::Array(Vec::new()));
    let entries = entries
        .as_array_mut()
        .ok_or(format!("technology in {SAVED} must be a list."))?;
    entries.retain(|entry| entry.get("name").and_then(Value::as_str) != Some(&checks.name));
    entries.push(entry);
    let text = toml::to_string(&file).map_err(|error| error.to_string())?;
    Ok(format!("{HEADER}{text}"))
}
