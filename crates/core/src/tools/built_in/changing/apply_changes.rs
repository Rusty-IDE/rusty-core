//! The tool that changes files.

use std::sync::Arc;

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::drafts::{draft_all, Draft};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{
        built_in::{
            answers::file_problem,
            checking::{AfterChanges, QuickCheck},
        },
        ChangeRefused, FileChange, FileError, Files, ToolAbout, TypedTool,
    },
};

/// Creates, changes and deletes files.
///
/// The projects they belong to are checked at once, because a model that has to ask for it needs another turn and often
/// forgets. The changes stay when the check fails.
pub struct ApplyChanges {
    files: Arc<dyn Files>,
    after: AfterChanges,
}

/// What to change.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeArguments {
    /// The changes, made in this order. Put everything that belongs together in one call.
    changes: Vec<Change>,
    /// What is checked afterwards. Use `test` when you changed test files.
    #[serde(default)]
    check: QuickCheck,
}

/// One change.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Replace a piece of an existing file.
    Replace {
        /// The file.
        path: WorkspacePath,
        /// The text to replace, copied exactly, spaces included. It must be in the file once: add lines around it
        /// until it is.
        old_text: String,
        /// The text to put in its place. Empty to remove the old text.
        new_text: String,
        /// Replace every place that has the old text.
        #[serde(default)]
        everywhere: bool,
    },
    /// Create a new file.
    Create {
        /// The file. Folders that are missing are created.
        path: WorkspacePath,
        /// Everything in it.
        // Weak models often call it `content`, and a refusal makes them write the whole file again.
        #[serde(alias = "content")]
        text: String,
    },
    /// Replace everything in an existing file. Only when most of it changes.
    Rewrite {
        /// The file.
        path: WorkspacePath,
        /// Everything in it.
        // Weak models often call it `content`, and a refusal makes them write the whole file again.
        #[serde(alias = "content")]
        text: String,
        /// Its version, as `read_file` or the last change showed it.
        version: String,
    },
    /// Delete a file.
    Delete {
        /// The file.
        path: WorkspacePath,
    },
}

impl ApplyChanges {
    /// Changes these files and checks them afterwards.
    pub fn new(files: Arc<dyn Files>, after: AfterChanges) -> Self {
        Self { files, after }
    }
}

#[async_trait]
impl TypedTool for ApplyChanges {
    type Arguments = ChangeArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("apply_changes".into()),
            description: "Changes files. Takes all changes of a step in one call and makes all of them or, when one is \
                          not possible, none. Several changes of one file are made one after another. Then it checks quickly \
                          whether the changed projects still compile. The changes stay when they do not: correct them \
                          with the next call. It does not run all tests."
                .into(),
            access: vec![Access::ReadFiles, Access::WriteFiles],
            extra_access: vec![Access::RunCommands],
            // The check limits itself and can wait for the user.
            timeout: Timeout::None,
            old_names: ["edit_file", "write_file"]
                .map(|name| ToolName(name.into()))
                .into(),
        }
    }

    async fn run(&self, arguments: ChangeArguments, scope: &RunScope) -> ToolOutcome {
        let drafts = match draft_all(arguments.changes, self.files.as_ref()).await {
            Ok(drafts) => drafts,
            Err(problems) => return refused(ToolProblem::BadArguments, &problems),
        };
        let changes: Vec<FileChange> = drafts.iter().filter_map(Draft::change).collect();
        if scope.cancel.is_cancelled() {
            return ToolOutcome::Stopped { facts: Vec::new() };
        }
        let mut facts = match self.files.change(&changes, scope).await {
            Ok(facts) => facts,
            Err(_) if scope.cancel.is_cancelled() => {
                return ToolOutcome::Stopped { facts: Vec::new() };
            }
            Err(refusal) => return not_written(&refusal),
        };
        let changed: Vec<_> = changes.iter().map(|change| change.path().clone()).collect();
        let (check, found) = self.after.check(&changed, arguments.check, scope).await;
        facts.extend(found);
        if scope.cancel.is_cancelled() {
            return ToolOutcome::Stopped { facts };
        }
        ToolOutcome::Done {
            text: format!("{}\n{check}", report(&drafts)).trim_end().into(),
            facts,
        }
    }
}

fn report(drafts: &[Draft]) -> String {
    let lines: Vec<_> = drafts.iter().map(Draft::report).collect();
    lines.join("\n")
}

/// A file changed between reading and writing it, or the user or the disk refused.
fn not_written(refusal: &ChangeRefused) -> ToolOutcome {
    let any = |is: fn(&FileError) -> bool| refusal.problems.iter().any(|(_, error)| is(error));
    let problem = if any(|error| *error == FileError::OutOfDate) {
        ToolProblem::OutOfDate
    } else if any(|error| matches!(error, FileError::NotAllowed(_))) {
        ToolProblem::Refused
    } else {
        ToolProblem::WorkFailed
    };
    let problems = refusal.problems.iter();
    let problems: Vec<_> = problems
        .map(|(path, error)| file_problem(path, error))
        .collect();
    refused(problem, &problems)
}

fn refused(problem: ToolProblem, problems: &[String]) -> ToolOutcome {
    ToolOutcome::Failed {
        problem,
        text: format!("No file was changed.\n- {}", problems.join("\n- ")),
        facts: Vec::new(),
    }
}
