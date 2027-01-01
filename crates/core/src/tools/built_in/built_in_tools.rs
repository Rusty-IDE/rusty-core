//! Gives a run the built-in tools.

use std::{path::Path, sync::Arc};

use async_trait::async_trait;

use super::{
    ask_user::AskUserTool,
    changing::ApplyChanges,
    check_workflow::CheckWorkflow,
    checking::{AfterChanges, ProjectInfo, RunCheck, RunChecks, SaveChecks},
    debugging::DebuggerTool,
    finding_commits::FindCommit,
    investigating::CaseFile,
    list_files::ListFiles,
    profiling::Profile,
    reading::ReadFile,
    reading_logs::ReadLog,
    reading_plans::ReadPlan,
    reading_programs::ReadProgramFile,
    repeating::Repeat,
    running::{BackgroundJob, KeptOutputs, ReadOutput, RunCommand},
    searching::SearchCodebase,
    specifying::{ArchiveChange, CheckSpec, CheckTasks, FinishTask},
    start_agent::StartAgent,
    switch_skill::SwitchSkill,
    task_list::TaskList,
    trying_apps::{Apps, RunApp},
    trying_pages::{LookAtPage, OpenPage, Pages, UsePage},
    trying_windows::{LookAtWindow, UseMouse, UseWindow, Windows},
    workflow_step::EndStep,
};
use crate::{
    protocol::{AppTriedBy, Jobs, RunScope, Tool},
    tools::{
        Commands, Files, SmallModel, ToolEnvironment, ToolSource, ToolSourceError, Typed, Workspace,
    },
};

/// The tools of this folder.
pub struct BuiltInTools;

#[async_trait]
impl ToolSource for BuiltInTools {
    /// Without commands, a run can still read what earlier commands of the chat printed.
    async fn tools(
        &self,
        environment: &ToolEnvironment,
        _: &RunScope,
    ) -> Result<Vec<Arc<dyn Tool>>, ToolSourceError> {
        let ToolEnvironment { outputs, jobs, .. } = environment;
        let files = &environment.workspace.files;
        let checks = RunChecks::new(&environment.workspace, outputs);
        let after = AfterChanges::new(files.clone(), checks.clone());
        let mut tools = file_tools(files, &environment.small_model, after);
        let small_model = environment.small_model.outputs.clone();
        let read_output = ReadOutput::new(outputs.clone(), small_model);
        tools.push(Arc::new(Typed::new(read_output)));
        tools.push(Arc::new(Typed::new(SwitchSkill::new(environment))));
        tools.push(Arc::new(Typed::new(TaskList)));
        tools.extend(reading_tools(&environment.workspace.folder, outputs));
        let check_workflow = CheckWorkflow::new(environment.workspace.clone());
        tools.push(Arc::new(Typed::new(check_workflow)));
        tools.extend(spec_tools(&environment.workspace));
        let start_agent = StartAgent(environment.sub_agents.clone());
        tools.push(Arc::new(Typed::new(start_agent)));
        if environment.user.can_answer() {
            let ask_user = AskUserTool(environment.user.clone());
            tools.push(Arc::new(Typed::new(ask_user)));
        }
        if let Some(commands) = &environment.workspace.commands {
            let run_app = RunApp::new(commands.clone(), outputs.clone(), jobs.clone());
            let apps = run_app.apps();
            tools.extend(command_tools(commands, outputs, jobs));
            tools.push(Arc::new(Typed::new(run_app)));
            tools.extend(trying_tools(&environment.workspace, &apps, outputs));
            let project = environment.workspace.folder.clone();
            tools.extend(finding_tools(project, commands, outputs, jobs));
            let finish_task = FinishTask::new(&environment.workspace, commands, outputs);
            tools.push(Arc::new(Typed::new(finish_task)));
            if let Some(work) = &environment.workflow {
                let end_step = EndStep::new(work, commands.clone(), environment);
                tools.push(Arc::new(Typed::new(end_step)));
            }
        }
        if let Some(checks) = checks {
            tools.extend(check_tools(files, checks, jobs));
        }
        Ok(tools)
    }
}

/// The tools for files, always in this order.
pub(super) fn file_tools(
    files: &Arc<dyn Files>,
    small_model: &SmallModel,
    after: AfterChanges,
) -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(Typed::new(ReadFile::new(
            files.clone(),
            small_model.reading.clone(),
        ))),
        Arc::new(Typed::new(ListFiles::new(files.clone()))),
        Arc::new(Typed::new(SearchCodebase::new(
            files.clone(),
            small_model.searching.clone(),
        ))),
        Arc::new(Typed::new(ApplyChanges::new(files.clone(), after))),
    ]
}

/// Those of the skills that find something out, without starting a program. Always in this order.
fn reading_tools(project: &Arc<Path>, outputs: &Arc<KeptOutputs>) -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(Typed::new(CaseFile::new(project.clone()))),
        Arc::new(Typed::new(ReadProgramFile::new(project.clone()))),
        Arc::new(Typed::new(ReadLog::new(project.clone(), outputs.clone()))),
        Arc::new(Typed::new(ReadPlan::new(project.clone()))),
    ]
}

/// Those of the skills for specs, always in this order. The one that finishes tasks needs commands.
fn spec_tools(workspace: &Workspace) -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(Typed::new(CheckSpec::new(workspace.clone()))),
        Arc::new(Typed::new(CheckTasks::new(workspace.clone()))),
        Arc::new(Typed::new(ArchiveChange::new(workspace.clone()))),
    ]
}

/// The tools for commands, always in this order.
pub(super) fn command_tools(
    commands: &Arc<dyn Commands>,
    outputs: &Arc<KeptOutputs>,
    jobs: &Arc<dyn Jobs>,
) -> Vec<Arc<dyn Tool>> {
    let run_command = RunCommand::new(commands.clone(), outputs.clone(), jobs.clone());
    let debugger = DebuggerTool::new(commands.clone(), outputs.clone(), jobs.clone());
    vec![
        Arc::new(Typed::new(run_command)),
        Arc::new(Typed::new(BackgroundJob::new(jobs.clone()))),
        Arc::new(Typed::new(debugger)),
    ]
}

/// Those that use the started apps as a user would, always in this order. For pages there has to be a browser.
fn trying_tools(
    workspace: &Workspace,
    apps: &Arc<Apps>,
    outputs: &Arc<KeptOutputs>,
) -> Vec<Arc<dyn Tool>> {
    let mut tools: Vec<Arc<dyn Tool>> = Vec::new();
    if let Some(browser) = workspace.browser.clone() {
        let pages = Arc::new(Pages::new(browser, outputs.clone(), AppTriedBy::Page));
        tools.push(Arc::new(Typed::new(OpenPage::new(
            pages.clone(),
            apps.clone(),
        ))));
        tools.push(Arc::new(Typed::new(UsePage(pages.clone()))));
        tools.push(Arc::new(Typed::new(LookAtPage(pages))));
    }
    if let Some(desktop) = workspace.desktop.clone() {
        let windows = Arc::new(Windows::new(desktop, apps.clone(), outputs.clone()));
        tools.push(Arc::new(Typed::new(UseWindow(windows.clone()))));
        tools.push(Arc::new(Typed::new(LookAtWindow(windows.clone()))));
        tools.push(Arc::new(Typed::new(UseMouse(windows))));
    }
    tools
}

/// Those that find the cause of a problem, always in this order.
fn finding_tools(
    project: Arc<Path>,
    commands: &Arc<dyn Commands>,
    outputs: &Arc<KeptOutputs>,
    jobs: &Arc<dyn Jobs>,
) -> Vec<Arc<dyn Tool>> {
    let repeat = Repeat::new(commands.clone(), outputs.clone(), jobs.clone());
    let find_commit = FindCommit::new(project, commands.clone(), outputs.clone(), jobs.clone());
    let profile = Profile::new(commands.clone(), outputs.clone());
    vec![
        Arc::new(Typed::new(repeat)),
        Arc::new(Typed::new(find_commit)),
        Arc::new(Typed::new(profile)),
    ]
}

/// The tools for project checks, always in this order.
pub(super) fn check_tools(
    files: &Arc<dyn Files>,
    checks: RunChecks,
    jobs: &Arc<dyn Jobs>,
) -> Vec<Arc<dyn Tool>> {
    let run_check = RunCheck::new(files.clone(), checks, jobs.clone());
    vec![
        Arc::new(Typed::new(run_check)),
        Arc::new(Typed::new(ProjectInfo::new(files.clone()))),
        Arc::new(Typed::new(SaveChecks::new(files.clone()))),
    ]
}
