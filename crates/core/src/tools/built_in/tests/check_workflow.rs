//! Checking a workflow file.

use std::{ffi::OsString, path::Path, sync::Arc};

use serde_json::json;

use super::support::{done, failed};
use crate::{
    protocol::{CallId, Tool, ToolCall, ToolName, ToolOutcome, ToolProblem},
    test_support::{no_changes, project, run_scope},
    tools::{built_in::check_workflow::CheckWorkflow, Typed, Workspace},
};

const FILE: &str = ".rusty/workflows/release.md";

/// Checks the workflow `name` in a project with these files, whose folder `bin` is where programs are looked for.
async fn check(files: &[(&str, &str)], name: &str) -> ToolOutcome {
    let (folder, disk) = project(files);
    for program in ["bin/good", "app/run.sh"] {
        let program = folder.path().join(program);
        if program.exists() {
            allow_to_run(&program);
        }
    }
    let workspace = Workspace {
        browser: None,
        desktop: None,
        folder: folder.path().into(),
        changes: no_changes(&disk),
        files: Arc::new(disk),
        commands: None,
        search_path: Some(OsString::from(folder.path().join("bin"))),
    };
    let id = CallId("1".into());
    let call = ToolCall {
        call: id.clone(),
        tool: ToolName("check_workflow".into()),
        arguments: json!({ "name": name }),
    };
    let tool = Typed::new(CheckWorkflow::new(workspace));
    tool.check(&call.arguments).expect("the form is right");
    tool.run(call, &run_scope().for_call(id, Vec::new())).await
}

#[cfg(unix)]
fn allow_to_run(program: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let all = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(program, all).expect("it is ours");
}

#[cfg(not(unix))]
fn allow_to_run(_: &Path) {}

#[tokio::test]
async fn a_file_without_doubts_is_only_repeated() {
    let release = "# Release\n## Test\n- done when: `good --all`\n- done when: `./run.sh` in app\n## Tag\n- ask me\n";
    let files = [(FILE, release), ("bin/good", ""), ("app/run.sh", "")];
    let (text, facts) = done(check(&files, "release").await);
    assert!(
        text.starts_with("The core understood \"Release\""),
        "{text}"
    );
    assert!(text.ends_with("the user has to agree"), "{text}");
    assert_eq!(facts, []);
}

#[cfg(unix)]
#[tokio::test]
async fn everything_that_may_not_be_meant_is_named() {
    let release = "# Release\n## Test\n- Ask me first.\n## Build\n- done when: `bad x`\n- done when: `bad y`\n\
                   - done when: `./off.sh` in app\n- done when: `good` in dist\n";
    let files = [(FILE, release), ("bin/good", ""), ("app/off.sh", "")];
    let (text, _) = done(check(&files, "release").await);
    let (_, doubts) = text
        .split_once("Look at these again:\n")
        .expect("there are some");
    let expected = "\
- Step 1 counts as done as soon as the agent says so.
- \"- Ask me first.\" is only advice for the agent. A rule is \"- ask me\" with nothing after it, or \"- done when: `command`\".
- The folder dist does not exist now.
- The program ./off.sh was not found, or cannot be run.
- The program bad was not found, or cannot be run.";
    assert_eq!(doubts, expected);
}

#[tokio::test]
async fn every_mistake_is_named_with_its_line() {
    let broken = "# Release\n- ask me\n## Test\n- done when: npm test\n";
    let (text, _) = done(check(&[(FILE, broken)], "release").await);
    let heading = ".rusty/workflows/release.md cannot be used until this is corrected:\n- line 2: ";
    assert!(text.starts_with(heading), "{text}");
    assert!(text.contains("\n- line 4: write it like this"), "{text}");
}

#[tokio::test]
async fn a_name_that_leads_to_no_workflow_is_refused() {
    let (problem, text) = failed(check(&[(FILE, "")], "other").await);
    assert_eq!(problem, ToolProblem::BadArguments);
    assert!(
        text.starts_with(".rusty/workflows/other.md: the file does not exist"),
        "{text}"
    );
    for name in ["old/release", "../secret", "plans/old/albums", "plans/../x"] {
        let (_, text) = failed(check(&[(FILE, "")], name).await);
        assert!(text.contains("is not the name of a workflow"), "{text}");
    }
}

#[tokio::test]
async fn a_plan_is_checked_too() {
    let plan = "# Albums\n## Saved\n- done when: `good`\n## Shown\n";
    let files = [(".rusty/plans/albums.md", plan), ("bin/good", "")];
    let (text, _) = done(check(&files, "plans/albums").await);
    assert!(text.contains("understood \"Albums\""), "{text}");
    assert!(
        text.ends_with("- Step 2 counts as done as soon as the agent says so."),
        "{text}"
    );
}
