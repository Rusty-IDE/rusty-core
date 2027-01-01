//! The workflow of a run.

use super::parts::CoreParts;
use crate::{
    context::conversation::StoredConversation,
    protocol::{Entry, OpenWorkflow, Reason, WorkflowChoice},
    recipe::Recipe,
    workflows::{file_of, find_workflows, read_workflow, FoundWorkflows},
};

impl CoreParts {
    /// The workflows of the project, as they are now.
    pub async fn workflows(&self) -> FoundWorkflows {
        let project = self.workspace.folder().to_owned();
        let found = tokio::task::spawn_blocking(move || find_workflows(&project));
        found.await.unwrap_or_default()
    }
}

/// The one the user starts, at its first step. Otherwise the chat goes on with its own, unless that is finished.
pub(super) async fn workflow_of(
    recipe: &Recipe,
    chat: &StoredConversation,
    core: &CoreParts,
) -> Result<Option<OpenWorkflow>, Reason> {
    let name = match &recipe.workflow {
        Some(WorkflowChoice::Start(name)) => name,
        Some(WorkflowChoice::StartText { name, text }) => {
            return match read_workflow(name.clone(), text) {
                Ok(workflow) => Ok(Some(OpenWorkflow::new(workflow))),
                Err(problems) => Err(Reason(format!(
                    "This cannot be started. {}",
                    problems.join("; ")
                ))),
            };
        }
        Some(WorkflowChoice::Leave) => return Ok(None),
        None => {
            let open = chat.work_notes().workflow;
            return Ok(open.filter(|open| open.current().is_some()));
        }
    };
    let FoundWorkflows {
        workflows,
        problems,
    } = core.workflows().await;
    let mut workflows = workflows.into_iter();
    if let Some(workflow) = workflows.find(|workflow| workflow.name == *name) {
        return Ok(Some(OpenWorkflow::new(workflow)));
    }
    let file = format!("{}: ", file_of(name));
    let about_it = problems.into_iter().filter(|it| it.0.starts_with(&file));
    let about_it: Vec<_> = about_it.map(|problem| problem.0).collect();
    Err(Reason(if about_it.is_empty() {
        format!("The workflow \"{}\" does not exist.", name.0)
    } else {
        format!("The workflow cannot be used. {}", about_it.join("; "))
    }))
}

/// What to add to the chat before the user's message, when they started or gave up a workflow.
pub(super) fn about_workflow(
    choice: Option<&WorkflowChoice>,
    open: Option<&OpenWorkflow>,
) -> Option<Entry> {
    match choice? {
        WorkflowChoice::Start(_) | WorkflowChoice::StartText { .. } => {
            Some(Entry::WorkflowStarted(open?.workflow.clone()))
        }
        WorkflowChoice::Leave => Some(Entry::WorkflowLeft),
    }
}
