//! Gives a run the built-in tools.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    ask_user::AskUserTool,
    changing::ApplyChanges,
    check_workflow::CheckWorkflow,
    checking::{AfterChanges, ProjectInfo, RunCheck, RunChecks, SaveChecks},
    debugging::DebuggerTool,
    investigating::CaseFile,
    list_files::ListFiles,
    reading::ReadFile,
    reading_plans::ReadPlan,
    reading_programs::ReadProgramFile,
    running::{BackgroundJob, KeptOutputs, ReadOutput, RunCommand},
    searching::SearchCodebase,
    start_agent::StartAgent,
    switch_skill::SwitchSkill,
    task_list::TaskList,
    workflow_step::EndStep,
};
use crate::{
    protocol::{Jobs, RunScope, Tool},
    tools::{Commands, Files, SmallModel, ToolEnvironment, ToolSource, ToolSourceError, Typed},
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
        let case_file = CaseFile::new(environment.workspace.folder.clone());
        tools.push(Arc::new(Typed::new(case_file)));
        let read_program_file = ReadProgramFile::new(environment.workspace.folder.clone());
        tools.push(Arc::new(Typed::new(read_program_file)));
        let read_plan = ReadPlan::new(environment.workspace.folder.clone());
        tools.push(Arc::new(Typed::new(read_plan)));
        let check_workflow = CheckWorkflow::new(environment.workspace.clone());
        tools.push(Arc::new(Typed::new(check_workflow)));
        let start_agent = StartAgent(environment.sub_agents.clone());
        tools.push(Arc::new(Typed::new(start_agent)));
        if environment.user.can_answer() {
            let ask_user = AskUserTool(environment.user.clone());
            tools.push(Arc::new(Typed::new(ask_user)));
        }
        if let Some(commands) = &environment.workspace.commands {
            tools.extend(command_tools(commands, outputs, jobs));
            if let Some(work) = &environment.workflow {
                let end_step = EndStep::new(work, commands.clone(), outputs.clone());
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
