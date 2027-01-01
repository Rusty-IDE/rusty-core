//! The tool that compares the tasks of a change with its spec and with the project.

use std::{path::Path, time::Duration};

use async_trait::async_trait;

use super::{
    change_folder::{ChangeFolder, WhichChange},
    report,
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome},
    specs::{task_problems, Project, Task},
    tools::{is_installed, ToolAbout, TypedTool, Workspace},
};

/// Checks `tasks.md`.
///
/// Known weakness: files that are only drafts count as missing, because it looks at the disk.
pub struct CheckTasks {
    workspace: Workspace,
}

impl CheckTasks {
    /// Checks the changes of this workspace.
    pub fn new(workspace: Workspace) -> Self {
        Self { workspace }
    }

    async fn check(&self, which: WhichChange) -> Result<ToolOutcome, ToolOutcome> {
        let change = ChangeFolder::new(&self.workspace, which.change)?;
        let spec = change.spec().await?;
        change.read("design.md").await?;
        let (_, tasks) = change.read("tasks.md").await?;
        let tasks = Task::read(&tasks.text);
        let search_path = self.workspace.search_path.as_deref();
        let has_program = |program: &str, folder: &Path| is_installed(program, folder, search_path);
        let project = Project {
            place: &change.place(),
            has_program: &has_program,
        };
        let found = task_problems(&tasks, &spec.criteria(), &project);
        let good = format!(
            "Each of the {} criteria has a task, and the {} tasks have what they need.",
            spec.criteria().len(),
            tasks.len()
        );
        let next = "Whether a check really shows its criterion, only you can say.";
        Ok(report(&found, &good, next))
    }
}

#[async_trait]
impl TypedTool for CheckTasks {
    type Arguments = WhichChange;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("check_tasks".into()),
            description: "Compares the tasks.md of a change with its spec and with the project: criteria without a task, files that do \
                          not exist, tasks without a command that checks them, and a wrong order. Changes nothing and runs nothing."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(30)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, which: WhichChange, _: &RunScope) -> ToolOutcome {
        self.check(which).await.unwrap_or_else(|why| why)
    }
}
