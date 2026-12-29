//! Runs real programs. Each test takes a second at most, or a little over two when a program will not end.

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use tempfile::TempDir;
use tokio::time::sleep;

use crate::{
    protocol::{CallId, Command, CommandLimits, LiveEvent, RunScope, WaitingFor, WorkspacePath},
    test_support::{command, new_folder, run_scope, watched_run_scope},
    tools::{CommandEnd, CommandError, CommandResult, Commands, LocalCommands},
};

const MOMENT: Duration = Duration::from_millis(300);
const PLENTY: Duration = Duration::from_secs(60);

fn stop_after(total: Duration, quiet: Option<Duration>) -> Option<CommandLimits> {
    Some(CommandLimits { total, quiet })
}

fn commands_in(folder: &TempDir) -> LocalCommands {
    LocalCommands::new(folder.path().into(), None)
}

fn script(text: &str) -> Command {
    command("sh", &["-c", text])
}

async fn run(command: Command) -> Result<CommandResult, CommandError> {
    commands_in(&new_folder()).run(command, &run_scope()).await
}

async fn appears(file: &Path) -> bool {
    for _ in 0..50 {
        if file.exists() {
            return true;
        }
        sleep(Duration::from_millis(20)).await;
    }
    false
}

#[tokio::test]
async fn a_command_that_ended_gives_its_output_and_exit_code() {
    let result = run(script("echo out; echo problem >&2; exit 3"))
        .await
        .expect("it starts");
    assert_eq!(result.end, CommandEnd::Exited(3));
    assert!(result.output.contains("out\n") && result.output.contains("problem\n"));
    assert_eq!(result.cut, 0);
}

#[tokio::test]
async fn a_program_that_does_not_exist_does_not_start() {
    let result = run(command("no-such-program", &[])).await;
    assert!(
        matches!(&result, Err(CommandError::DidNotStart(why)) if why.contains("no-such-program"))
    );
}

#[tokio::test]
async fn programs_are_found_where_the_app_says() {
    let folder = new_folder();
    let nowhere = LocalCommands::new(folder.path().into(), Some("/nowhere".into()));
    let result = nowhere.run(command("ls", &[]), &run_scope()).await;
    assert!(
        matches!(result, Err(CommandError::DidNotStart(_))),
        "{result:?}"
    );
}

#[tokio::test]
async fn a_program_that_waits_for_input_gets_none() {
    let result = run(command("cat", &[])).await.expect("it starts");
    assert_eq!(result.end, CommandEnd::Exited(0));
}

#[tokio::test]
async fn a_command_is_stopped_at_its_limits_and_keeps_its_output() {
    let mut slow = script("while true; do echo step; sleep 0.05; done");
    slow.limits = stop_after(MOMENT, None);
    let mut quiet = script("echo step; sleep 30");
    quiet.limits = stop_after(PLENTY, Some(MOMENT));
    for (command, expected) in [
        (slow, CommandEnd::TookTooLong),
        (quiet, CommandEnd::WentQuiet),
    ] {
        let result = run(command).await.expect("it starts");
        assert_eq!(result.end, expected);
        assert!(result.output.starts_with("step\n"));
    }
}

#[tokio::test]
async fn a_command_that_keeps_printing_is_not_quiet() {
    let mut busy = script("for i in 1 2 3 4 5 6; do echo $i; sleep 0.1; done");
    busy.limits = stop_after(PLENTY, Some(MOMENT));
    assert_eq!(
        run(busy).await.expect("it starts").end,
        CommandEnd::Exited(0)
    );
}

#[tokio::test]
async fn a_stopped_command_can_clean_up() {
    let folder = new_folder();
    let mut careful = script("trap 'touch cleaned; exit' TERM; while true; do sleep 0.05; done");
    careful.limits = stop_after(MOMENT, None);
    commands_in(&folder)
        .run(careful, &run_scope())
        .await
        .expect("it starts");
    assert!(folder.path().join("cleaned").exists());
}

/// Starts a program that ignores the request to end, and that starts another one. The second writes `late` after three
/// seconds, unless it was stopped too.
const STUBBORN: &str = "trap '' TERM; touch started; (sleep 3; touch late) & wait; sleep 30";

#[tokio::test]
async fn cancelling_stops_everything_the_command_started() {
    let (folder, scope) = (new_folder(), run_scope());
    let commands = commands_in(&folder);
    let start = Instant::now();
    let stop = async {
        assert!(appears(&folder.path().join("started")).await);
        scope.cancel.cancel();
    };
    let (result, ()) = tokio::join!(commands.run(script(STUBBORN), &scope), stop);
    assert_eq!(result, Err(CommandError::Cancelled));
    assert!(start.elapsed() < Duration::from_secs(3));
    sleep(Duration::from_millis(1200)).await;
    assert!(!folder.path().join("late").exists());
}

#[tokio::test]
async fn a_command_that_is_cut_off_leaves_nothing_running() {
    let folder = new_folder();
    let commands = commands_in(&folder);
    let scope = run_scope();
    let cut_off = async { assert!(appears(&folder.path().join("started")).await) };
    tokio::select! {
        result = commands.run(script(STUBBORN), &scope) => panic!("{result:?}"),
        () = cut_off => {}
    }
    sleep(Duration::from_millis(3200)).await;
    assert!(!folder.path().join("late").exists());
}

#[tokio::test]
async fn only_the_end_of_a_long_output_is_kept() {
    let result = run(script(
        "head -c 3000000 /dev/zero | tr '\\0' x; echo; echo end",
    ))
    .await;
    let result = result.expect("it starts");
    assert!(result.output.ends_with("\nend\n"));
    assert_eq!(result.output.len() + result.cut, 3_000_005);
    assert_eq!(result.output.len(), 2 * 1024 * 1024);
}

#[tokio::test]
async fn output_is_shown_while_the_command_runs() {
    let (scope, mut seen) = watched_run_scope();
    let call = CallId("call-1".into());
    let scope = scope.for_call(call.clone(), Vec::new());
    let folder = new_folder();
    commands_in(&folder)
        .run(script("echo hello"), &scope)
        .await
        .expect("it starts");
    let text = "hello\n".into();
    assert_eq!(seen.try_recv(), Ok(LiveEvent::ToolOutput { call, text }));
}

/// Runs two builds that fail when the other one is working.
async fn build_in(folders: [&str; 2], scope: &RunScope) -> [CommandEnd; 2] {
    let folder = new_folder();
    let make = folder.path().join("make");
    let text = "#!/bin/sh\nmkdir ../busy || exit 1; sleep 0.3; rmdir ../busy\n";
    std::fs::write(&make, text).expect("the folder is there");
    make_executable(&make);
    for project in ["one", "two"] {
        std::fs::create_dir_all(folder.path().join(project).join(".git"))
            .expect("the folder is there");
    }
    let commands = Arc::new(LocalCommands::new(
        folder.path().into(),
        Some(path_with(folder.path())),
    ));
    let build = |project: &str| {
        let mut build = command("make", &[]);
        build.folder = WorkspacePath::new(project).expect("it is inside");
        let commands = commands.clone();
        async move { commands.run(build, scope).await.expect("it starts").end }
    };
    let (first, second) = tokio::join!(build(folders[0]), build(folders[1]));
    [first, second]
}

fn make_executable(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let everyone = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(file, everyone).expect("the file is ours");
}

fn path_with(folder: &Path) -> std::ffi::OsString {
    format!("{}:/bin:/usr/bin", folder.display()).into()
}

#[tokio::test]
async fn builds_of_one_project_take_turns_and_others_do_not_wait() {
    let (scope, mut seen) = watched_run_scope();
    let done = CommandEnd::Exited(0);
    assert_eq!(build_in(["one", "one"], &scope).await, [done, done]);
    assert_eq!(
        seen.try_recv(),
        Ok(LiveEvent::Waiting(WaitingFor::OtherBuild))
    );
    assert_eq!(seen.try_recv(), Ok(LiveEvent::WaitOver));

    let ends = build_in(["one", "two"], &scope).await;
    assert!(
        ends.contains(&CommandEnd::Exited(1)),
        "they ran at the same time: {ends:?}"
    );
    assert!(seen.try_recv().is_err());
}

#[tokio::test]
async fn a_server_does_not_keep_builds_waiting() {
    let folder = new_folder();
    let make = folder.path().join("make");
    std::fs::write(&make, "#!/bin/sh\ntouch started; sleep 0.$1\n").expect("the folder is ours");
    make_executable(&make);
    let commands = LocalCommands::new(folder.path().into(), Some(path_with(folder.path())));
    let scope = run_scope();
    let mut server = command("make", &["9"]);
    server.limits = None;
    let build = async {
        assert!(appears(&folder.path().join("started")).await);
        commands.run(command("make", &["0"]), &scope).await
    };
    tokio::select! {
        ended = commands.run(server, &scope) => panic!("the build waited: {ended:?}"),
        built = build => assert_eq!(built.expect("it starts").end, CommandEnd::Exited(0)),
    }
}
