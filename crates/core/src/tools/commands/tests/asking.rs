//! No command starts without permission.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::{mpsc, oneshot, watch};

use crate::{
    protocol::{
        Access, Action, Approval, ApprovalRequest, Approver, CallId, Command, Reason, Risk,
        RunScope,
    },
    test_support::{command, new_folder, path, run_scope, Answers},
    tools::{
        AskingCommands, CommandEnd, CommandError, CommandResult, Commands, Line, LocalCommands,
        Talk,
    },
};

/// Says that the command ran.
struct Ran;

#[async_trait]
impl Commands for Ran {
    async fn run(&self, _: Command, _: &RunScope) -> Result<CommandResult, CommandError> {
        Ok(ran())
    }
}

fn ran() -> CommandResult {
    CommandResult {
        end: CommandEnd::Exited(0),
        output: String::new(),
        cut: 0,
    }
}

/// What came of `rm notes.txt`, and what the user was asked.
async fn remove_notes(
    answer: Approval,
    scope: &RunScope,
) -> (Result<CommandResult, CommandError>, Vec<ApprovalRequest>) {
    let answers = Arc::new(Answers::new(answer));
    let commands = AskingCommands::new(Arc::new(Ran), answers.clone());
    let result = commands.run(command("rm", &["notes.txt"]), scope).await;
    let asked = answers.asked();
    (result, asked)
}

#[tokio::test]
async fn a_command_runs_only_when_the_answer_is_yes() {
    let why = Some(Reason::new("I need them"));
    let table = [
        (Approval::Once, Ok(ran())),
        (Approval::ForSession, Ok(ran())),
        (
            Approval::Refused(why.clone()),
            Err(CommandError::Refused(why)),
        ),
    ];
    for (answer, expected) in table {
        let (result, asked) = remove_notes(answer, &run_scope()).await;
        assert_eq!(result, expected);
        assert_eq!(asked.len(), 1);
    }
}

#[tokio::test]
async fn the_question_names_the_call_and_the_risk() {
    let scope = run_scope().for_call(CallId("call-1".into()), Vec::new());
    let (_, asked) = remove_notes(Approval::Once, &scope).await;
    assert_eq!(asked[0].call, Some(CallId("call-1".into())));
    assert_eq!(asked[0].risk, Risk::Destructive);
}

#[tokio::test]
async fn what_the_pass_refuses_is_never_asked() {
    let limited = run_scope().for_call(CallId("call-1".into()), vec![Access::RunCommands]);
    let (result, asked) = remove_notes(Approval::Once, &limited).await;
    assert!(
        matches!(result, Err(CommandError::Refused(Some(_)))),
        "{result:?}"
    );
    assert_eq!(asked, []);
}

#[tokio::test]
async fn a_command_does_not_start_after_the_run_was_stopped() {
    let scope = run_scope();
    scope.cancel.cancel();
    let (result, _) = remove_notes(Approval::Once, &scope).await;
    assert_eq!(result, Err(CommandError::Cancelled));
}

/// Lets programs start and refuses every line.
struct NoLines;

#[async_trait]
impl Approver for NoLines {
    async fn approve(&self, request: ApprovalRequest, _: &RunScope) -> Approval {
        match request.action {
            Action::TypeLine { .. } => Approval::Refused(None),
            Action::OpenPage { .. }
            | Action::UseMouse { .. }
            | Action::RunCommand(_)
            | Action::ChangeFiles(_)
            | Action::EndStep { .. } => Approval::Once,
        }
    }
}

#[tokio::test]
async fn a_refused_line_is_not_typed_and_the_program_goes_on() {
    let folder = new_folder();
    let real = Arc::new(LocalCommands::new(folder.path().into(), None));
    let commands = AskingCommands::new(real, Arc::new(NoLines));
    let (lines, to_type) = mpsc::channel(1);
    let talk = Talk {
        lines: to_type,
        printed: watch::Sender::default(),
    };
    let (typed, answer) = oneshot::channel();
    let line = Line {
        text: "touch typed".into(),
        scope: run_scope(),
        typed,
    };
    lines.send(line).await.expect("there is room");
    drop(lines);
    let result = commands.talk(command("sh", &[]), talk, &run_scope()).await;
    assert_eq!(result.expect("it ran").end, CommandEnd::Exited(0));
    assert_eq!(answer.await, Ok(Err(CommandError::Refused(None))));
    assert!(!folder.path().join("typed").exists());
}

#[tokio::test]
async fn one_yes_is_enough_for_the_same_command_of_one_call() {
    let answers = Arc::new(Answers::new(Approval::Once));
    let commands = AskingCommands::new(Arc::new(Ran), answers.clone());
    let call = |id: &str| run_scope().for_call(CallId(id.into()), Vec::new());
    for (scope, argument, asked) in [
        (call("1"), "a", 1),
        (call("1"), "a", 1),
        (call("1"), "b", 2),
        (call("2"), "a", 3),
        // A finish check belongs to no call.
        (run_scope(), "a", 4),
        (run_scope(), "a", 5),
    ] {
        let command = command("test", &[argument]);
        commands.run(command, &scope).await.expect("it is allowed");
        assert_eq!(answers.asked().len(), asked);
    }
}

#[tokio::test]
async fn only_git_may_move_a_copy_without_a_question() {
    let answers = Arc::new(Answers::new(Approval::Once));
    let commands = AskingCommands::new(Arc::new(Ran), answers.clone());
    let copy = ".rusty/chats/copies/1";
    for (program, arguments, folder, asked) in [
        ("git", &["bisect", "good"][..], copy, 0),
        ("git", &["worktree", "remove", "--force", "."], copy, 0),
        ("git", &["bisect", "good"], ".", 1),
        ("git", &["bisect", "good"], ".rusty/chats/copies", 2),
        ("git", &["bisect", "run", "rm", "-r", "/"], copy, 3),
        ("./git", &["bisect", "good"], copy, 4),
    ] {
        let mut command = command(program, arguments);
        command.folder = path(folder);
        commands
            .run(command, &run_scope())
            .await
            .expect("it is allowed");
        assert_eq!(answers.asked().len(), asked, "{program} {arguments:?}");
    }
}
