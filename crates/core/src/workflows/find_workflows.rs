//! Finds the workflows of a project.

use std::{fs, io, path::Path};

use super::workflow_file::read_workflow;
use crate::protocol::{Reason, Workflow, WorkflowName};

/// Where the workflows of a project are.
pub const WORKFLOWS_FOLDER: &str = ".rusty/workflows";

/// The workflows of a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundWorkflows {
    /// Those that can be started.
    pub workflows: Vec<Workflow>,
    /// What is wrong with the others, with the path of the file.
    pub problems: Vec<Reason>,
}

/// The workflows in `.rusty/workflows`, by the name of their file. It reads files, so it can take a moment.
///
/// Only `.md` files count. The `.json` files beside them belong to the old core.
pub fn find_workflows(project: &Path) -> FoundWorkflows {
    let mut found = FoundWorkflows::default();
    let entries = match fs::read_dir(project.join(WORKFLOWS_FOLDER)) {
        Ok(entries) => entries,
        Err(problem) if problem.kind() == io::ErrorKind::NotFound => return found,
        Err(problem) => {
            found.problem(WORKFLOWS_FOLDER, &problem.to_string());
            return found;
        }
    };
    let names = entries.flatten().map(|entry| entry.file_name());
    let mut names: Vec<_> = names
        .filter_map(|name| Some(name.to_str()?.strip_suffix(".md")?.to_owned()))
        .collect();
    names.sort();
    for name in names {
        let path = format!("{WORKFLOWS_FOLDER}/{name}.md");
        let text = fs::read_to_string(project.join(&path));
        let read = text
            .map_err(|problem| vec![problem.to_string()])
            .and_then(|text| read_workflow(WorkflowName(name), &text));
        match read {
            Ok(workflow) => found.workflows.push(workflow),
            Err(problems) => problems.iter().for_each(|it| found.problem(&path, it)),
        }
    }
    found
}

impl FoundWorkflows {
    fn problem(&mut self, path: &str, problem: &str) {
        self.problems.push(Reason(format!("{path}: {problem}")));
    }
}
