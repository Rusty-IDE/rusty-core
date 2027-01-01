//! Which tools a run gets.

use std::sync::Arc;

use crate::{
    protocol::ToolSpec,
    test_support::{built_in_specs::built_in_specs, new_folder},
    tools::{Commands, LocalCommands},
};

/// The names of the tools, in order.
async fn offered(commands: Option<Arc<dyn Commands>>) -> Vec<String> {
    let name = |spec: &ToolSpec| spec.name.0.clone();
    let specs = built_in_specs(commands).await;
    specs.iter().map(name).collect()
}

#[tokio::test]
async fn commands_are_offered_only_where_they_can_run() {
    let always = [
        "read_file",
        "list_files",
        "search_codebase",
        "apply_changes",
        "read_output",
        "switch_skill",
        "task_list",
        "case_file",
        "read_program_file",
        "read_log",
        "read_plan",
        "check_workflow",
        "check_spec",
        "check_tasks",
        "archive_change",
        "start_agent",
        "ask_user",
    ];
    assert_eq!(offered(None).await, always);

    let folder = new_folder();
    let commands = LocalCommands::new(folder.path().into(), None);
    let all = offered(Some(Arc::new(commands))).await;
    assert_eq!(all[..17], always);
    assert_eq!(
        all[17..],
        [
            "run_command",
            "background_job",
            "debugger",
            "run_app",
            "repeat",
            "find_commit",
            "profile",
            "finish_task",
            "run_check",
            "project_info",
            "save_checks"
        ]
    );
}
