//! The tool that reads a workflow file or a plan as the core does. It belongs to the skills `workflow-author` and `long-build`.
//!
//! One mistake makes such a file unusable, and a line that is almost a rule is not enforced. The agent that writes the file
//! cannot see either. The tool runs nothing, because a proof may belong to something that must not happen yet.

use std::{collections::BTreeSet, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::answers::file_failed;
use crate::{
    protocol::{
        Access, Proof, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, Workflow,
        WorkflowName, WorkspacePath,
    },
    tools::{is_installed, ToolAbout, TypedTool, Workspace},
    workflows::{file_of, not_enforced, read_workflow, understood, WORKFLOWS_FOLDER},
};

/// Checks workflow files.
pub struct CheckWorkflow {
    workspace: Workspace,
}

/// Which file to check.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowArguments {
    /// The name of its file, without `.md`: `release` for `.rusty/workflows/release.md`, and `plans/albums` for the plan
    /// `.rusty/plans/albums.md`.
    name: String,
}

impl CheckWorkflow {
    /// Checks the workflows of this workspace.
    pub fn new(workspace: Workspace) -> Self {
        Self { workspace }
    }

    /// What is allowed but probably not meant.
    fn doubts(&self, workflow: &Workflow) -> Vec<String> {
        let unproven = workflow.steps.iter().zip(1..);
        let unproven = unproven.filter(|(step, _)| step.proofs.is_empty() && !step.asks_user);
        let unproven = unproven.map(|(_, number)| {
            format!("Step {number} counts as done as soon as the agent says so.")
        });
        let advice = not_enforced(workflow).into_iter().map(|line| {
            format!(
                "\"{}\" is only advice for the agent. A rule is \"- ask me\" with nothing after it, or \
                 \"- done when: `command`\".",
                line.trim()
            )
        });
        let proofs = workflow.steps.iter().flat_map(|step| &step.proofs);
        // Several proofs often use the same program or folder.
        let missing: BTreeSet<_> = proofs.filter_map(|proof| self.missing(proof)).collect();
        unproven.chain(advice).chain(missing).collect()
    }

    fn missing(&self, proof: &Proof) -> Option<String> {
        let folder = self.workspace.folder.join(proof.folder.as_str());
        if !folder.is_dir() {
            return Some(format!(
                "The folder {} does not exist now.",
                proof.folder.as_str()
            ));
        }
        let search_path = self.workspace.search_path.as_deref();
        let installed = is_installed(&proof.program, &folder, search_path);
        (!installed).then(|| {
            format!(
                "The program {} was not found, or cannot be run.",
                proof.program
            )
        })
    }
}

#[async_trait]
impl TypedTool for CheckWorkflow {
    type Arguments = WorkflowArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("check_workflow".into()),
            description: "Reads the file of a workflow or a plan as the core does. Says what is wrong with it, or what the core will \
                          enforce in each step and what may not be as you meant it. Runs none of the commands."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(30)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: WorkflowArguments, _: &RunScope) -> ToolOutcome {
        let name = WorkflowName(arguments.name);
        let alone = name.0.strip_prefix(WorkflowName::PLANS).unwrap_or(&name.0);
        let path = match WorkspacePath::new(file_of(&name)) {
            Ok(path) if !alone.contains('/') => path,
            _ => return not_a_name(&name.0),
        };
        let file = match self.workspace.files.read(&path).await {
            Ok(file) => file,
            Err(error) => return file_failed(&path, &error),
        };
        let text = match read_workflow(name, &file.text) {
            Ok(workflow) => {
                let mut parts = vec![understood(&workflow)];
                parts.extend(list("Look at these again:", &self.doubts(&workflow)));
                parts.join("\n\n")
            }
            Err(problems) => {
                let heading = format!("{} cannot be used until this is corrected:", path.as_str());
                list(&heading, &problems).unwrap_or(heading)
            }
        };
        ToolOutcome::Done {
            text,
            facts: Vec::new(),
        }
    }
}

fn list(heading: &str, lines: &[String]) -> Option<String> {
    (!lines.is_empty()).then(|| format!("{heading}\n- {}", lines.join("\n- ")))
}

fn not_a_name(name: &str) -> ToolOutcome {
    ToolOutcome::Failed {
        problem: ToolProblem::BadArguments,
        text: format!(
            "\"{name}\" is not the name of a workflow or a plan. For {WORKFLOWS_FOLDER}/release.md it is \"release\". Files in \
             folders below that one are not found."
        ),
        facts: Vec::new(),
    }
}
