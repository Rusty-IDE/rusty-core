//! Finding a commit in a real repository.

use std::{fs, process::Command, sync::Arc};

use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::FindCommit;
use crate::{
    protocol::{Approval, CallId, RunScope, ToolOutcome},
    test_support::{new_folder, put, run_scope, Answers},
    tools::{AskingCommands, BackgroundJobs, LocalCommands, TypedTool, COPIES},
};

struct Bench {
    folder: TempDir,
    /// The repository, counted from the folder.
    repository: &'static str,
    answers: Arc<Answers>,
    scope: RunScope,
    tool: FindCommit,
}

/// A repository with ten commits. In the sixth, `app/total` becomes wrong.
fn bench(repository: &'static str) -> Bench {
    let (folder, scope) = (new_folder(), run_scope());
    let (sender, _) = mpsc::channel(10);
    let answers = Arc::new(Answers::new(Approval::Once));
    let project = folder.path().canonicalize().expect("it is there");
    let real = Arc::new(LocalCommands::new(project.clone(), None));
    let commands = Arc::new(AskingCommands::new(real, answers.clone()));
    let jobs = Arc::new(BackgroundJobs::new(
        scope.clone(),
        sender,
        Default::default(),
    ));
    let bench = Bench {
        folder,
        repository,
        answers,
        scope: scope.for_call(CallId("1".into()), Vec::new()),
        tool: FindCommit::new(project.into(), commands, Arc::default(), jobs),
    };
    bench.git(&["init", "-q", "-b", "main"]);
    for commit in 1..=10 {
        bench.put("app/total", if commit < 6 { "right" } else { "wrong" });
        bench.put("app/number", &commit.to_string());
        bench.git(&["add", "."]);
        bench.git(&["commit", "-q", "-m", &format!("change {commit}")]);
    }
    bench
}

impl Bench {
    fn put(&self, name: &str, text: &str) {
        put(
            self.folder.path(),
            &format!("{}/{name}", self.repository),
            text,
        );
    }

    fn git(&self, arguments: &[&str]) -> String {
        let place = self.folder.path().join(self.repository);
        fs::create_dir_all(&place).expect("the folder is ours");
        let who = ["-c", "user.name=a", "-c", "user.email=a@example.com"];
        let output = Command::new("git")
            .args(who)
            .args(arguments)
            .current_dir(place)
            .output();
        let output = output.expect("git is there");
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    async fn call(&self, arguments: Value) -> ToolOutcome {
        let arguments = serde_json::from_value(arguments).expect("they are correct");
        self.tool.run(arguments, &self.scope).await
    }

    async fn read(&self, arguments: Value) -> String {
        match self.call(arguments).await {
            ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
            ToolOutcome::Stopped { .. } => panic!("nobody stopped it"),
        }
    }

    /// Nothing may be left, and nothing of the user may have changed.
    fn is_as_before(&self) {
        assert_eq!(self.git(&["worktree", "list"]).lines().count(), 1);
        assert_eq!(self.git(&["branch", "--show-current"]).trim(), "main");
        let copies = fs::read_dir(self.folder.path().join(COPIES)).expect("it was made");
        assert_eq!(copies.count(), 1, "only the file for Git");
    }
}

fn shell(script: &str, folder: &str) -> Value {
    json!({ "program": "sh", "arguments": ["-c", script], "folder": folder })
}

#[tokio::test]
async fn the_commit_is_found_and_the_files_of_the_user_stay() {
    let bench = bench(".");
    bench.put("app/number", "not committed");
    let text = bench
        .read(json!({ "run": shell("grep right total", "app"), "good": "HEAD~9" }))
        .await;
    assert!(text.contains("change 6"), "{text}");
    assert!(text.contains("HEAD~9 passes and HEAD fails."), "{text}");
    assert!(
        text.contains("\nbad: ") && text.contains("\ngood: "),
        "{text}"
    );
    let number = fs::read_to_string(bench.folder.path().join("app/number"));
    assert_eq!(number.expect("it is there"), "not committed");
    bench.is_as_before();
    // The names of the commits, the copy, and the test.
    assert_eq!(
        bench.answers.asked().len(),
        3,
        "{:?}",
        bench.answers.asked()
    );
}

#[tokio::test]
async fn a_new_test_is_put_into_every_commit_of_an_inner_repository() {
    let bench = bench("shop");
    bench.put(
        "app/test.sh",
        "echo ran >> total.log; grep right total || echo wrong total; grep -q right total",
    );
    let text = bench
        .read(json!({
            "run": { "program": "sh", "arguments": ["test.sh"], "folder": "shop/app" },
            "good": "HEAD~9",
            "files": ["shop/app/test.sh"],
            "fails_with": "wrong total",
        }))
        .await;
    assert!(text.contains("change 6"), "{text}");
    bench.is_as_before();
}

#[tokio::test]
async fn commits_that_are_not_ready_are_left_out() {
    let bench = bench(".");
    let arguments = json!({
        "run": shell("grep right total", "app"),
        "prepare": shell("echo changed > number.old; n=$(cat number); echo x > number; [ $n -lt 5 ] || [ $n -gt 7 ]", "app"),
        "good": "HEAD~9",
    });
    let text = bench.read(arguments).await;
    assert!(text.contains("\nskip: "), "{text}");
    // Any of them can be it, and Git names them.
    assert!(text.contains("HEAD~9 passes and HEAD fails."), "{text}");
    bench.is_as_before();
}

#[tokio::test]
async fn both_ends_are_tried_first() {
    let bench = bench(".");
    let right = shell("grep right total", "app");
    let table = [
        (
            json!({ "run": right, "good": "HEAD~2" }),
            "HEAD~2 fails too.",
        ),
        (
            json!({ "run": right, "good": "HEAD~9", "bad": "HEAD~6" }),
            "HEAD~6 passes, so no commit broke it.",
        ),
        (
            json!({ "run": right, "good": "HEAD~9", "fails_with": "something else" }),
            "HEAD could not be judged.",
        ),
    ];
    for (arguments, expected) in table {
        let text = bench.read(arguments).await;
        assert!(text.starts_with(expected), "{text}");
        bench.is_as_before();
    }
    let text = bench
        .read(json!({ "run": right, "good": "no-such-tag" }))
        .await;
    assert!(text.contains("no-such-tag"), "{text}");
}

#[tokio::test]
async fn a_search_that_is_stopped_leaves_nothing_behind() {
    let bench = bench(".");
    let cancel = bench.scope.cancel.clone();
    let stop = async {
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        cancel.cancel();
    };
    let call = bench.call(json!({ "run": shell("sleep 30", "app"), "good": "HEAD~9" }));
    let (outcome, ()) = tokio::join!(call, stop);
    assert!(
        matches!(outcome, ToolOutcome::Stopped { .. }),
        "{outcome:?}"
    );
    bench.is_as_before();
}
