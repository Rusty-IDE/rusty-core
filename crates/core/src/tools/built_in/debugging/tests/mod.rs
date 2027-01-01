//! The debugger tool: with small scripts that behave like a debugger, and with real ones.

mod answers;
mod real;
mod rules;

use std::{fs, os::unix::fs::PermissionsExt, sync::Arc};

use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::DebuggerTool;
use crate::{
    protocol::{
        Approval, ApprovalRequest, CallId, JobResult, Jobs, RunScope, Tool, ToolCall, ToolName,
        ToolOutcome,
    },
    test_support::{new_folder, put, run_scope, Answers},
    tools::{AskingCommands, BackgroundJobs, LocalCommands, Typed},
};

struct Bench {
    folder: TempDir,
    answers: Arc<Answers>,
    jobs: Arc<BackgroundJobs>,
    scope: RunScope,
    ended: mpsc::Receiver<JobResult>,
    tool: Typed<DebuggerTool>,
}

/// A debugger tool in a new folder, for a user who always answers this.
fn bench(answer: Approval) -> Bench {
    let (folder, scope) = (new_folder(), run_scope());
    let (sender, ended) = mpsc::channel(10);
    let answers = Arc::new(Answers::new(answer));
    let jobs = Arc::new(BackgroundJobs::new(
        scope.clone(),
        sender,
        Default::default(),
    ));
    let real = Arc::new(LocalCommands::new(folder.path().into(), None));
    let commands = Arc::new(AskingCommands::new(real, answers.clone()));
    let tool = DebuggerTool::new(commands, Arc::default(), jobs.clone());
    Bench {
        folder,
        answers,
        jobs,
        scope,
        ended,
        tool: Typed::new(tool),
    }
}

impl Bench {
    /// Puts a script there that can be started.
    fn script(&self, name: &str, text: &str) {
        put(self.folder.path(), name, format!("#!/bin/sh\n{text}\n"));
        let everyone = fs::Permissions::from_mode(0o755);
        let file = self.folder.path().join(name);
        fs::set_permissions(file, everyone).expect("it is ours");
    }

    async fn call(&self, arguments: Value) -> ToolOutcome {
        let id = CallId("1".into());
        let call = ToolCall {
            call: id.clone(),
            tool: ToolName("debugger".into()),
            arguments,
        };
        self.tool.check(&call.arguments).expect("the form is right");
        let scope = self.scope.for_call(id, Vec::new());
        self.tool.run(call, &scope).await
    }

    /// What the model reads when it goes well.
    async fn done(&self, arguments: Value) -> String {
        let outcome = self.call(arguments).await;
        let ToolOutcome::Done { text, .. } = outcome else {
            panic!("{outcome:?}");
        };
        text
    }

    async fn failed(&self, arguments: Value) -> String {
        let outcome = self.call(arguments).await;
        let ToolOutcome::Failed { text, .. } = outcome else {
            panic!("{outcome:?}");
        };
        text
    }

    fn asked(&self) -> Vec<ApprovalRequest> {
        self.answers.asked()
    }

    fn is_open(&self) -> bool {
        !self.jobs.running().is_empty()
    }
}

fn open(program: &str, arguments: &[&str]) -> Value {
    json!({ "program": program, "arguments": arguments })
}
