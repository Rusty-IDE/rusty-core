//! The tool that shows the projects of the workspace.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::projects::{find_projects, CheckKind, Project, SAVED};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{Files, ToolAbout, TypedTool},
};

/// How many parts of a project are named.
const MOST_PARTS: usize = 12;

/// Shows the projects and their checks.
pub struct ProjectInfo {
    files: Arc<dyn Files>,
}

/// Where to look.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InfoArguments {
    /// Only the projects in this folder. Leave it out for all.
    #[serde(default)]
    path: WorkspacePath,
}

impl ProjectInfo {
    /// Looks at these files.
    pub fn new(files: Arc<dyn Files>) -> Self {
        Self { files }
    }
}

#[async_trait]
impl TypedTool for ProjectInfo {
    type Arguments = InfoArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("project_info".into()),
            description: "Shows the projects of the workspace: where they are, what they are built with, and the command \
                          for each check that run_check knows."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(60)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: InfoArguments, scope: &RunScope) -> ToolOutcome {
        let near = std::slice::from_ref(&arguments.path);
        let projects = match find_projects(self.files.as_ref(), near, scope).await {
            Ok(projects) => projects,
            Err(_) if scope.cancel.is_cancelled() => {
                return ToolOutcome::Stopped { facts: Vec::new() };
            }
            Err(text) => {
                return ToolOutcome::Failed {
                    problem: ToolProblem::WorkFailed,
                    text,
                    facts: Vec::new(),
                }
            }
        };
        let shown: Vec<_> = projects
            .iter()
            .filter(|project| project.part_of.is_none())
            .filter(|project| project.folder.below(&arguments.path).is_some())
            .map(|project| about(project, &projects))
            .collect();
        let text = if shown.is_empty() {
            format!(
                "No project was recognised here. Look at its README, its CI files and what it is built with. Save how it \
                 is checked with save_checks, which keeps it in {SAVED}."
            )
        } else {
            shown.join("\n\n")
        };
        ToolOutcome::Done {
            text,
            facts: Vec::new(),
        }
    }
}

fn about(project: &Project, all: &[Project]) -> String {
    let title = format!(
        "{} ({})",
        project.folder.as_str(),
        project.technologies.join(", ")
    );
    let checks = CheckKind::ALL.into_iter().flat_map(|kind| {
        project
            .checks
            .iter()
            .filter(move |check| check.kind == kind)
            .map(|check| {
                let folder = if check.folder == project.folder {
                    String::new()
                } else {
                    format!(" (in {})", check.folder.as_str())
                };
                format!("- {}: {}{folder}", check.kind.name(), check.line())
            })
    });
    let mut lines: Vec<_> = std::iter::once(title).chain(checks).collect();
    if project.checks.is_empty() {
        lines.push("- no check is known. save_checks can add one".into());
    }
    let parts: Vec<_> = all
        .iter()
        .filter(|part| part.part_of.as_ref() == Some(&project.folder))
        .map(|part| part.folder.as_str())
        .collect();
    if !parts.is_empty() {
        let more = parts.len().saturating_sub(MOST_PARTS);
        let more = if more == 0 {
            String::new()
        } else {
            format!(" and {more} more")
        };
        let shown = parts[..parts.len().min(MOST_PARTS)].join(", ");
        lines.push(format!("- parts that can be checked alone: {shown}{more}"));
    }
    lines.join("\n")
}
