//! Finds the workflows and the plans of a project.

use std::{fs, io, path::Path};

use super::workflow_file::read_workflow;
use crate::protocol::{Reason, Workflow, WorkflowName};

/// Where the workflows of a project are.
pub const WORKFLOWS_FOLDER: &str = ".rusty/workflows";

/// Where its plans are.
pub const PLANS_FOLDER: &str = ".rusty/plans";

/// The workflows of a project, and then its plans.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundWorkflows {
    /// Those that can be started.
    pub workflows: Vec<Workflow>,
    /// What is wrong with the others, with the path of the file.
    pub problems: Vec<Reason>,
}

/// The workflows in `.rusty/workflows` and the plans in `.rusty/plans`, by the names of their files. It reads files, so it can
/// take a moment.
///
/// Only `.md` files count. The `.json` files beside them belong to the old core.
pub fn find_workflows(project: &Path) -> FoundWorkflows {
    let mut found = FoundWorkflows::default();
    found.read_folder(project, WORKFLOWS_FOLDER, "");
    found.read_folder(project, PLANS_FOLDER, WorkflowName::PLANS);
    found
}

/// The file of a workflow or a plan, as seen from the project.
pub(crate) fn file_of(name: &WorkflowName) -> String {
    match name.0.strip_prefix(WorkflowName::PLANS) {
        Some(plan) => format!("{PLANS_FOLDER}/{plan}.md"),
        None => format!("{WORKFLOWS_FOLDER}/{}.md", name.0),
    }
}

impl FoundWorkflows {
    /// Reads all files in a folder. Their names get this in front.
    fn read_folder(&mut self, project: &Path, folder: &str, in_front: &str) {
        let entries = match fs::read_dir(project.join(folder)) {
            Ok(entries) => entries,
            Err(problem) if problem.kind() == io::ErrorKind::NotFound => return,
            Err(problem) => return self.problem(folder, &problem.to_string()),
        };
        let names = entries.flatten().map(|entry| entry.file_name());
        let mut names: Vec<_> = names
            .filter_map(|name| Some(format!("{in_front}{}", name.to_str()?.strip_suffix(".md")?)))
            .collect();
        names.sort();
        for name in names.into_iter().map(WorkflowName) {
            let path = file_of(&name);
            let text = fs::read_to_string(project.join(&path));
            let read = text
                .map_err(|problem| vec![problem.to_string()])
                .and_then(|text| read_workflow(name, &text));
            match read {
                Ok(workflow) => self.workflows.push(workflow),
                Err(problems) => problems.iter().for_each(|it| self.problem(&path, it)),
            }
        }
    }

    fn problem(&mut self, path: &str, problem: &str) {
        self.problems.push(Reason(format!("{path}: {problem}")));
    }
}
