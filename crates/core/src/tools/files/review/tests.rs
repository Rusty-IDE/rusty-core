//! When the user is asked about a change, and what the answer does.

use std::sync::Arc;

use crate::{
    protocol::{Action, Approval, CallId, FileRisk, Reason, Risk, WhyRisky},
    test_support::{path, project, run_scope, Answers},
    tools::{
        files::tests::project::{delete, holds, text_of, write},
        AskingFiles, ChangeRefused, DiskFiles, Expected, FileChange, FileError, Files,
    },
};

/// Lines `from` to `to`, each different.
fn numbered(from: usize, to: usize) -> String {
    (from..=to).map(|line| format!("line {line}\n")).collect()
}

/// Changes the files. Also returns the risks the user was asked about.
async fn change(
    files: &DiskFiles,
    changes: &[FileChange],
    answer: Approval,
) -> (Result<(), ChangeRefused>, Vec<FileRisk>) {
    let answers = Arc::new(Answers::new(answer));
    let asking = AskingFiles::new(Arc::new(files.clone()), answers.clone());
    let done = asking.change(changes, &run_scope()).await.map(|_| ());
    let asked = answers.asked().into_iter();
    let risks = asked.flat_map(|request| match request.action {
        Action::ChangeFiles(risks) => risks,
        other @ (Action::OpenPage { .. }
        | Action::UseMouse { .. }
        | Action::RunCommand(_)
        | Action::TypeLine { .. }
        | Action::EndStep { .. }) => {
            panic!("{other:?}")
        }
    });
    (done, risks.collect())
}

/// What the user is asked when a file with this text gets another one. `None` deletes it.
async fn asked(name: &str, before: &str, now: Option<&str>) -> Vec<WhyRisky> {
    let (_folder, files) = project(&[(name, before)]);
    let step = match now {
        Some(now) => write(name, now, holds(before)),
        None => delete(name, before),
    };
    let (done, risks) = change(&files, &[step], Approval::Once).await;
    assert_eq!(done, Ok(()));
    risks.into_iter().map(|risk| risk.why).collect()
}

fn lost(lost: usize, of: usize, first: &str) -> WhyRisky {
    let first = first.lines().map(String::from).collect();
    WhyRisky::MostIsLost { lost, of, first }
}

#[tokio::test]
async fn losing_much_of_a_file_is_asked() {
    let twenty = numbered(1, 20);
    let half = [lost(10, 20, &numbered(11, 20))];
    assert_eq!(asked("a.rs", &twenty, Some(&numbered(1, 10))).await, half);
    let gone = [lost(30, 30, &twenty)];
    assert_eq!(asked("a.rs", &numbered(1, 30), None).await, gone);
    assert_eq!(asked("a.rs", &numbered(1, 30), Some("")).await, gone);
    // 15 lines are left, a quarter less.
    let other = numbered(101, 115);
    let all = [lost(20, 20, &twenty)];
    assert_eq!(asked("a.rs", &twenty, Some(&other)).await, all);
}

#[tokio::test]
async fn ordinary_changes_are_not_asked() {
    let twenty = numbered(1, 20);
    let short = numbered(1, 19) + "\n\n\n";
    let indented = numbered(1, 15).replace("line", "    line");
    let table = [
        ("less than half is lost", &twenty, Some(numbered(1, 11))),
        ("it keeps its length", &twenty, Some(numbered(101, 116))),
        ("the file is short", &short, None),
        ("the lines only moved to the right", &twenty, Some(indented)),
    ];
    for (why, before, now) in table {
        assert_eq!(asked("a.rs", before, now.as_deref()).await, [], "{why}");
    }
}

#[tokio::test]
async fn lines_that_move_to_another_file_are_not_lost() {
    let text = numbered(1, 30);
    let (_folder, files) = project(&[("big.rs", &text)]);
    let split = [
        write("one.rs", &numbered(1, 15), Expected::Missing),
        write("two.rs", &numbered(16, 30), Expected::Missing),
        delete("big.rs", &text),
    ];
    let (done, risks) = change(&files, &split, Approval::Refused(None)).await;
    assert_eq!((done, risks), (Ok(()), Vec::new()));
}

#[tokio::test]
async fn files_with_secrets_are_asked_without_showing_them() {
    let secret = [
        ".env",
        "app/.env.local",
        "server.pem",
        "Release.KEYSTORE",
        "id_rsa",
    ];
    for name in secret {
        let why = asked(name, "A=1", Some("A=2")).await;
        assert_eq!(why, [WhyRisky::HoldsSecrets], "{name}");
        assert_eq!(asked(name, "A=1", None).await, why, "{name}");
    }
    for name in [".env.example", ".environment", "env.rs", "keys.rs"] {
        assert_eq!(asked(name, "A=1", Some("A=2")).await, [], "{name}");
    }
    let (_folder, files) = project(&[]);
    let new = [write(".env", "A=1", Expected::Missing)];
    let (_, risks) = change(&files, &new, Approval::Once).await;
    assert_eq!(risks, []);
}

#[tokio::test]
async fn after_a_no_nothing_is_written_and_the_model_learns_why() {
    let text = numbered(1, 30);
    let (_folder, files) = project(&[("a.rs", &text), ("b.rs", "b")]);
    let changes = [write("b.rs", "new", holds("b")), delete("a.rs", &text)];
    let table = [
        (None, "30 of its 30 lines would be lost"),
        (
            Some(Reason::new("use edits")),
            "30 of its 30 lines would be lost. The reason given: use edits",
        ),
    ];
    for (reason, expected) in table {
        let (done, _) = change(&files, &changes, Approval::Refused(reason)).await;
        let problems = vec![(path("a.rs"), FileError::NotAllowed(expected.into()))];
        assert_eq!(done, Err(ChangeRefused { problems }));
        assert_eq!(text_of(&files, "b.rs").await, Ok("b".into()));
    }
}

#[tokio::test]
async fn a_change_that_is_not_possible_is_not_asked() {
    let (_folder, files) = project(&[("a.rs", &numbered(1, 30))]);
    let old = [delete("a.rs", "an older text")];
    let (done, risks) = change(&files, &old, Approval::Once).await;
    let problems = vec![(path("a.rs"), FileError::OutOfDate)];
    assert_eq!((done, risks), (Err(ChangeRefused { problems }), Vec::new()));
}

#[tokio::test]
async fn the_question_names_the_call_and_offers_no_grant() {
    let text = numbered(1, 30);
    let (_folder, files) = project(&[("a.rs", &text)]);
    let answers = Arc::new(Answers::new(Approval::Once));
    let asking = AskingFiles::new(Arc::new(files), answers.clone());
    let scope = run_scope().for_call(CallId("call-1".into()), Vec::new());
    let done = asking.change(&[delete("a.rs", &text)], &scope).await;
    assert!(done.is_ok(), "{done:?}");
    let asked = answers.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].call, Some(CallId("call-1".into())));
    assert_eq!(asked[0].risk, Risk::Destructive);
    assert_eq!(asked[0].grant, None);
}

#[tokio::test]
async fn nothing_is_written_after_the_run_was_stopped() {
    let text = numbered(1, 30);
    let (_folder, files) = project(&[("a.rs", &text)]);
    let asking = AskingFiles::new(
        Arc::new(files.clone()),
        Arc::new(Answers::new(Approval::Once)),
    );
    let scope = run_scope();
    scope.cancel.cancel();
    let done = asking.change(&[delete("a.rs", &text)], &scope).await;
    let problems = vec![(path("a.rs"), FileError::Cancelled)];
    assert_eq!(done, Err(ChangeRefused { problems }));
    assert_eq!(text_of(&files, "a.rs").await, Ok(text));
}
