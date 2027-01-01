//! A run whose commands end as a test says.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;

use crate::{
    protocol::{
        Access, CallDecision, CallId, Command, Fact, JobResult, Jobs, Ruling, RunScope, Tool,
        ToolArguments, ToolCallRequest, ToolName, ToolOutcome, ToolRule, ToolRunner,
    },
    test_support::{no_changes, project, run_scope},
    tools::{
        built_in::{
            built_in_tools::{check_tools, file_tools},
            checking::{
                projects::{find_projects, CheckKind, Project},
                AfterChanges, RunChecks,
            },
        },
        BackgroundJobs, CommandEnd, CommandError, CommandResult, Commands, DiskFiles, SmallModel,
        Toolbox, Workspace,
    },
};

type Ending = Result<CommandResult, CommandError>;

/// Ends a command as the first entry says whose text is in it. Others end well and print nothing.
pub struct ScriptedCommands {
    endings: Vec<(&'static str, Ending)>,
    ran: Mutex<Vec<Command>>,
}

#[async_trait]
impl Commands for ScriptedCommands {
    async fn run(&self, command: Command, _: &RunScope) -> Ending {
        let line = line(&command);
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(command);
        let ending = self.endings.iter().find(|(text, _)| line.contains(text));
        ending.map_or_else(|| exit(0, ""), |(_, ending)| ending.clone())
    }
}

pub fn exit(code: i32, output: &str) -> Ending {
    ended(CommandEnd::Exited(code), output)
}

pub fn ended(end: CommandEnd, output: &str) -> Ending {
    Ok(CommandResult {
        end,
        output: output.into(),
        cut: 0,
    })
}

/// The command as `program argument (folder)`.
fn line(command: &Command) -> String {
    let words = std::iter::once(&command.program).chain(&command.arguments);
    let words: Vec<_> = words.map(String::as_str).collect();
    format!("{} ({})", words.join(" "), command.folder.as_str())
}

pub struct Bench {
    all_tools: Vec<Arc<dyn Tool>>,
    pub folder: TempDir,
    pub scope: RunScope,
    pub ended: mpsc::Receiver<JobResult>,
    commands: Arc<ScriptedCommands>,
    tools: Toolbox,
}

/// The file tools and the check tools for these files.
pub fn bench(files: &[(&str, &str)], endings: Vec<(&'static str, Ending)>) -> Bench {
    let (folder, disk) = project(files);
    let scope = run_scope();
    let commands = Arc::new(ScriptedCommands {
        endings,
        ran: Mutex::default(),
    });
    let real = folder.path().canonicalize().expect("it exists");
    let workspace = Workspace {
        folder: real.into(),
        changes: no_changes(&disk),
        files: Arc::new(disk),
        commands: Some(commands.clone()),
        browser: None,
        desktop: None,
        search_path: None,
    };
    let (sender, ended) = mpsc::channel(10);
    let jobs = BackgroundJobs::new(scope.clone(), sender, Default::default());
    let jobs: Arc<dyn Jobs> = Arc::new(jobs);
    let checks = RunChecks::new(&workspace, &Arc::default()).expect("it has commands");
    let after = AfterChanges::new(workspace.files.clone(), Some(checks.clone()));
    let mut tools = file_tools(&workspace.files, &SmallModel::default(), after);
    tools.extend(check_tools(&workspace.files, checks, &jobs));
    let allowed: Vec<_> = tools
        .iter()
        .map(|tool| ToolRule {
            tool: ToolName(tool.spec().name.0.clone()),
            ruling: Ruling::Allowed {
                without: Vec::new(),
            },
        })
        .collect();
    Bench {
        all_tools: tools.clone(),
        folder,
        scope,
        ended,
        commands,
        tools: Toolbox::new(tools, &allowed).expect("the names differ"),
    }
}

impl Bench {
    pub async fn call(&self, name: &str, arguments: Value) -> ToolOutcome {
        match self.tools.decide(&request(name, arguments), &[]) {
            CallDecision::Run(call) => self.tools.run(call, &self.scope).await,
            CallDecision::Refuse(refusal) => panic!("refused: {}", refusal.text),
        }
    }

    /// What the model reads, and the facts, however the call ended.
    pub async fn read(&self, name: &str, arguments: Value) -> (String, Vec<Fact>) {
        match self.call(name, arguments).await {
            ToolOutcome::Done { text, facts } | ToolOutcome::Failed { text, facts, .. } => {
                (text, facts)
            }
            ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
        }
    }

    /// What the model reads after a change by a tool that has to do without this access.
    pub async fn read_without(&self, changes: Value, access: Access) -> String {
        let rule = ToolRule {
            tool: ToolName("apply_changes".into()),
            ruling: Ruling::Allowed {
                without: vec![access],
            },
        };
        let tools = Toolbox::new(self.all_tools.clone(), &[rule]).expect("the names differ");
        let request = request("apply_changes", changes);
        let CallDecision::Run(call) = tools.decide(&request, &[]) else {
            panic!("it is allowed");
        };
        match tools.run(call, &self.scope).await {
            ToolOutcome::Done { text, .. } => text,
            other @ (ToolOutcome::Failed { .. } | ToolOutcome::Stopped { .. }) => {
                panic!("{other:?}")
            }
        }
    }

    /// The commands that ran since the last look.
    pub fn ran(&self) -> Vec<String> {
        let mut ran = self
            .commands
            .ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *ran).iter().map(line).collect()
    }
}

fn request(name: &str, arguments: Value) -> ToolCallRequest {
    ToolCallRequest {
        call: CallId("call-1".into()),
        name: name.into(),
        arguments: ToolArguments::Json(arguments),
    }
}

/// The projects among these files.
pub async fn found(files: &[(&str, &str)]) -> Vec<Project> {
    let (_folder, disk) = project(files);
    projects_in(&disk).await
}

pub async fn projects_in(disk: &DiskFiles) -> Vec<Project> {
    let found = find_projects(disk, &[], &run_scope()).await;
    found.expect("the descriptions are correct")
}

/// The checks that find something out, as `kind: command (folder)`.
pub fn lines(project: &Project) -> Vec<String> {
    lines_of(project, |kind| kind.finds_out())
}

/// The same for those that put something in order.
pub fn orderly_lines(project: &Project) -> Vec<String> {
    lines_of(project, |kind| !kind.finds_out())
}

fn lines_of(project: &Project, wanted: impl Fn(CheckKind) -> bool) -> Vec<String> {
    let line = |check: &crate::tools::built_in::checking::projects::Check| {
        format!(
            "{}: {} ({})",
            check.kind.name(),
            check.line(),
            check.folder.as_str()
        )
    };
    let checks = project.checks.iter().filter(|check| wanted(check.kind));
    checks.map(line).collect()
}
