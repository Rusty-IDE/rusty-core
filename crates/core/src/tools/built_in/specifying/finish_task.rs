//! The tool that checks a task and ticks it.

use std::{path::Path, sync::Arc};

use async_trait::async_trait;
use chrono::Local;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{change_folder::ChangeFolder, not_yet};
use crate::{
    protocol::{
        Access, Command, Fact, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath,
    },
    specs::{as_command, base_of, ticked, with_status, Status, Task, TaskCheck},
    tools::{
        built_in::running::{AnsweredCommand, KeptOutputs, PROOF_LIMITS},
        Commands, Expected, FileChange, FileContent, ToolAbout, TypedTool, Workspace,
    },
};

/// Finishes tasks. Nothing else has to tick a box, so a ticked one passed its check.
pub struct FinishTask {
    workspace: Workspace,
    commands: Arc<dyn Commands>,
    outputs: Arc<KeptOutputs>,
}

/// Which task is finished.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinishedTask {
    /// The folder of the change, such as `specs/changes/0004-photo-albums`.
    change: WorkspacePath,
    /// Its name, such as `T3`.
    task: String,
}

impl FinishTask {
    /// Finishes tasks in this workspace.
    pub fn new(
        workspace: &Workspace,
        commands: &Arc<dyn Commands>,
        outputs: &Arc<KeptOutputs>,
    ) -> Self {
        Self {
            workspace: workspace.clone(),
            commands: commands.clone(),
            outputs: outputs.clone(),
        }
    }

    async fn finish(
        &self,
        arguments: FinishedTask,
        scope: &RunScope,
    ) -> Result<ToolOutcome, ToolOutcome> {
        let change = ChangeFolder::new(&self.workspace, arguments.change)?;
        let (_, content) = change.read("tasks.md").await?;
        let tasks = Task::read(&content.text);
        let task = can_finish(&tasks, &arguments.task).map_err(not_yet)?;
        let mut facts = Vec::new();
        for check in task.checks(&base_of(&change.place(), &tasks)) {
            let command = command_of(&check, &self.workspace.folder).map_err(not_yet)?;
            facts.push(self.prove(command, scope).await?);
        }
        // A check can take minutes, and the file may be another one now.
        let (path, now) = change.read("tasks.md").await?;
        let Some(text) = ticked(&now.text, task) else {
            return Err(not_yet(
                "The task was changed meanwhile. Read tasks.md again.".into(),
            ));
        };
        let left = Task::read(&text).into_iter().find(|task| !task.is_done);
        let mut changes = vec![write(path, text, &now)];
        changes.extend(begun(&change).await?);
        let changed = self.workspace.files.change(&changes, scope).await;
        let changed = changed.map_err(|why| ToolOutcome::Failed {
            problem: ToolProblem::WorkFailed,
            text: format!("The checks passed, but the task was not ticked: {why}"),
            facts: facts.clone(),
        })?;
        facts.extend(changed);
        Ok(ToolOutcome::Done {
            text: done(task, left.as_ref()),
            facts,
        })
    }

    async fn prove(&self, command: Command, scope: &RunScope) -> Result<Fact, ToolOutcome> {
        let command = AnsweredCommand {
            command,
            commands: self.commands.clone(),
            outputs: self.outputs.clone(),
        };
        let explained = |name: &str, text: &str| {
            format!(
                "The task is not ticked, because `{name}` did not pass:\n{text}\n\nCorrect the cause and finish the task again. When \
                 the check itself is wrong, correct it in tasks.md, and say so."
            )
        };
        command.must_pass(explained, scope).await
    }
}

#[async_trait]
impl TypedTool for FinishTask {
    type Arguments = FinishedTask;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("finish_task".into()),
            description: "Finishes a task of a change: runs the commands in its line Check:, and ticks its box in tasks.md when they \
                          pass. So do not run them only for that, and never tick a box yourself."
                .into(),
            access: vec![Access::ReadFiles, Access::WriteFiles, Access::RunCommands],
            extra_access: Vec::new(),
            timeout: Timeout::None,
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: FinishedTask, scope: &RunScope) -> ToolOutcome {
        self.finish(arguments, scope)
            .await
            .unwrap_or_else(|why| why)
    }
}

/// The task with this name, or why it cannot be finished now.
fn can_finish<'a>(tasks: &'a [Task], id: &str) -> Result<&'a Task, String> {
    let find = |id: &str| tasks.iter().find(|task| task.id() == id);
    let task = find(id).ok_or_else(|| {
        let open = tasks.iter().filter(|task| !task.is_done).map(Task::id);
        let open = open.collect::<Vec<_>>().join(", ");
        format!("There is no task \"{id}\" in tasks.md. Open are: {open}.")
    })?;
    if task.is_done {
        return Err(format!("{id} is ticked already."));
    }
    let after = task.after();
    let open = after
        .iter()
        .filter(|id| find(id).is_some_and(|task| !task.is_done));
    let open: Vec<_> = open.copied().collect();
    if !open.is_empty() {
        return Err(format!(
            "{id} comes after {}. Finish that first.",
            open.join(", ")
        ));
    }
    if task.checks(Path::new("")).is_empty() {
        return Err(format!(
            "{id} has no command that checks it. Write one into tasks.md, such as Check: `npm test` in web."
        ));
    }
    Ok(task)
}

fn command_of(check: &TaskCheck, project: &Path) -> Result<Command, String> {
    let line = &check.command;
    let words = as_command(line).ok_or_else(|| format!("{line} cannot be read as a command."))?;
    let (program, arguments) = words;
    let folder = check.folder.strip_prefix(project).unwrap_or(&check.folder);
    let folder = WorkspacePath::new(folder.to_string_lossy()).map_err(|why| why.to_string())?;
    Ok(Command {
        program,
        arguments,
        folder,
        limits: Some(PROOF_LIMITS),
    })
}

/// The change is being built from its first finished task on.
async fn begun(change: &ChangeFolder<'_>) -> Result<Option<FileChange>, ToolOutcome> {
    let (path, content) = change.read("change.md").await?;
    if Status::of(&content.text) != Status::Planned {
        return Ok(None);
    }
    let today = Local::now().date_naive();
    let text = with_status(&content.text, Status::Building, today);
    Ok(text.map(|text| write(path, text, &content)))
}

fn write(path: WorkspacePath, text: String, before: &FileContent) -> FileChange {
    FileChange::Write {
        path,
        text,
        expected: Expected::Version(before.version.clone()),
    }
}

fn done(task: &Task, left: Option<&Task>) -> String {
    let next = match left {
        Some(next) if next.phase == task.phase => format!("The next one is {}.", next.title()),
        Some(next) => format!("This phase is built. \"{}\" comes next.", next.phase),
        None => "All tasks are ticked. Go through the criteria now.".into(),
    };
    format!("{} passed its checks and is ticked. {next}", task.id())
}
