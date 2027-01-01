//! The four tools, on real files in a temporary folder.

mod archiving;
mod building;
mod checking;

use std::{path::Path, sync::Arc};

use serde_json::Value;
use tempfile::TempDir;

use super::{ArchiveChange, CheckSpec, CheckTasks, FinishTask};
use crate::{
    protocol::{CallId, Tool, ToolCall, ToolOutcome},
    test_support::{no_changes, project, run_scope},
    tools::{Commands, LocalCommands, Typed, Workspace},
};

const CHANGE: &str = "specs/changes/0001-albums";

const SPEC: &str = "\
# Albums
## Why
## What changes
## Requirements
### R1: Names
Capability: photo-albums (adds \"Album names\")
Each album has a name.
- C1: WHEN it is saved THEN the name is kept.
- C2: WHEN the name is empty THEN nothing is saved.
## Out of scope
## Assumptions
## Open questions
";

const TASKS: &str = "\
## Phase 1: Store
- [ ] **T1** Keep it. R1 (C1)
  Check: `grep name store.txt`
## Phase 2: Refuse
- [ ] **T2** Refuse it. R1 (C2) after T1
  Files: `store.txt`
  Check: `grep empty store.txt`
";

struct Bench {
    folder: TempDir,
    tools: Vec<Arc<dyn Tool>>,
}

/// A planned change, with these files besides or instead.
fn bench(files: &[(&str, &str)]) -> Bench {
    let of = |name: &str| format!("{CHANGE}/{name}");
    let (folder, disk) = project(&[
        (
            &of("change.md"),
            "---\nstatus: planned\n---\n## History\n- Planned.\n",
        ),
        (&of("spec.md"), SPEC),
        (&of("design.md"), "# Design\n"),
        (&of("tasks.md"), TASKS),
        ("store.txt", "name\n"),
    ]);
    for (file, text) in files {
        crate::test_support::put(folder.path(), file, text);
    }
    let real = folder.path().canonicalize().expect("it exists");
    let commands: Arc<dyn Commands> = Arc::new(LocalCommands::new(real.clone(), None));
    let workspace = Workspace {
        folder: real.into(),
        changes: no_changes(&disk),
        files: Arc::new(disk),
        commands: Some(commands.clone()),
        browser: None,
        desktop: None,
        search_path: None,
    };
    let finish = FinishTask::new(&workspace, &commands, &Arc::default());
    let tools: Vec<Arc<dyn Tool>> = vec![
        Arc::new(Typed::new(CheckSpec::new(workspace.clone()))),
        Arc::new(Typed::new(CheckTasks::new(workspace.clone()))),
        Arc::new(Typed::new(finish)),
        Arc::new(Typed::new(ArchiveChange::new(workspace))),
    ];
    Bench { folder, tools }
}

impl Bench {
    async fn call(&self, name: &str, arguments: Value) -> ToolOutcome {
        let mut tools = self.tools.iter();
        let tool = tools.find(|tool| tool.spec().name.0 == name);
        let tool = tool.expect("there is such a tool");
        tool.check(&arguments).expect("the form is right");
        let id = CallId("1".into());
        let call = ToolCall {
            call: id.clone(),
            tool: tool.spec().name.clone(),
            arguments,
        };
        tool.run(call, &run_scope().for_call(id, Vec::new())).await
    }

    /// What the model reads when it worked.
    async fn done(&self, name: &str, arguments: Value) -> String {
        match self.call(name, arguments).await {
            ToolOutcome::Done { text, .. } => text,
            other @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => {
                panic!("{other:?}")
            }
        }
    }

    /// What the model reads when it did not.
    async fn failed(&self, name: &str, arguments: Value) -> String {
        match self.call(name, arguments).await {
            ToolOutcome::Failed { text, .. } => text,
            other @ (ToolOutcome::Done { .. } | ToolOutcome::Stopped { .. }) => {
                panic!("{other:?}")
            }
        }
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.path().join(Path::new(file))).ok()
    }
}
