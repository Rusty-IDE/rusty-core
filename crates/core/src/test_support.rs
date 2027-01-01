//! What the tests of several modules need.

pub mod built_in_specs;
pub mod fake_browser;
pub mod fake_desktop;
pub mod fake_model;
pub mod fake_provider;

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    protocol::{
        Approval, ApprovalRequest, Approver, Clock, Command, CommandLimits, ContextName,
        ContextSelection, ConversationId, CredentialName, IntegrationName, Limits, LiveEvent,
        LiveSender, Mode, ModelChoice, ModelName, ModelRef, ReplyFormat, RunId, RunPass, RunScope,
        SecretPolicy, Timestamp, WorkspacePath,
    },
    storage::Database,
    tools::{DiskFiles, OpenChanges, VirtualFiles},
};

/// A run whose live events nobody reads.
pub fn run_scope() -> RunScope {
    watched_run_scope().0
}

/// A run and its live events.
pub fn watched_run_scope() -> (RunScope, mpsc::Receiver<LiveEvent>) {
    let (live, seen) = mpsc::channel(100);
    let scope = RunScope {
        run: RunId(Uuid::from_u128(1)),
        conversation: ConversationId(Uuid::from_u128(2)),
        call: None,
        without: Vec::new(),
        cancel: CancellationToken::new(),
        live: LiveSender::new(move |event| drop(live.try_send(event))),
    };
    (scope, seen)
}

/// A command in the workspace folder that may take a minute.
pub fn command(program: &str, arguments: &[&str]) -> Command {
    let total = std::time::Duration::from_secs(60);
    Command {
        program: program.into(),
        arguments: arguments.iter().map(|arg| (*arg).into()).collect(),
        folder: path("."),
        limits: Some(CommandLimits { total, quiet: None }),
    }
}

/// An empty folder that is removed when the test ends.
pub fn new_folder() -> TempDir {
    tempfile::tempdir().expect("the system has a folder for this")
}

/// A path in the workspace.
pub fn path(path: &str) -> WorkspacePath {
    WorkspacePath::new(path).expect("it is inside")
}

/// A folder with these files.
pub fn project(files: &[(&str, &str)]) -> (TempDir, DiskFiles) {
    let folder = new_folder();
    for (name, text) in files {
        put(folder.path(), name, text);
    }
    let disk = DiskFiles::new(folder.path()).expect("the folder exists");
    (folder, disk)
}

/// For a workspace whose changes nobody asks for.
pub fn no_changes(files: &DiskFiles) -> OpenChanges {
    let drafts = VirtualFiles::open(Path::new("no-drafts.json"), files.clone());
    OpenChanges::Drafts(drafts.expect("there are none"))
}

/// Writes a file as another program would.
pub fn put(folder: &Path, name: &str, text: impl AsRef<[u8]>) {
    let file = folder.join(name);
    fs::create_dir_all(file.parent().expect("it is in a folder")).expect("the folder is ours");
    fs::write(file, text).expect("the folder is ours");
}

/// Answers every question the same way and keeps what was asked.
pub struct Answers {
    answer: Approval,
    asked: Mutex<Vec<ApprovalRequest>>,
}

impl Answers {
    pub fn new(answer: Approval) -> Self {
        Self {
            answer,
            asked: Mutex::default(),
        }
    }

    pub fn asked(&self) -> Vec<ApprovalRequest> {
        self.asked.lock().expect("no test panics here").clone()
    }
}

#[async_trait]
impl Approver for Answers {
    async fn approve(&self, request: ApprovalRequest, _: &RunScope) -> Approval {
        let mut asked = self.asked.lock().expect("no test panics here");
        asked.push(request);
        self.answer.clone()
    }
}

/// A clock that only moves when it is told to.
pub struct Watch(Mutex<Timestamp>);

impl Watch {
    /// A database in memory, and its clock.
    pub fn database() -> (Database, Arc<Self>) {
        let watch = Arc::new(Self(Mutex::new(Timestamp::UNIX_EPOCH)));
        let database = Database::in_memory(watch.clone());
        (database.expect("memory works"), watch)
    }

    pub fn pass(&self, time: Duration) {
        *self.0.lock().expect("no test panics here") += time;
    }
}

impl Clock for Watch {
    fn now(&self) -> Timestamp {
        *self.0.lock().expect("no test panics here")
    }
}

/// A model that does not exist.
pub fn model() -> ModelRef {
    ModelRef {
        integration: IntegrationName("test".into()),
        model: ModelName("large".into()),
        credential: CredentialName("mine".into()),
        effort: None,
    }
}

/// The rules of a run that may do nothing special.
pub fn pass(model: ModelRef) -> RunPass {
    RunPass {
        run: RunId(Uuid::from_u128(1)),
        conversation: ConversationId(Uuid::from_u128(2)),
        parent: None,
        mode: Mode::Execute,
        tools: Vec::new(),
        mcp_servers: Vec::new(),
        context: ContextSelection {
            name: ContextName("main".into()),
            skills: None,
            parts: Vec::new(),
        },
        workflow: None,
        goal: None,
        models: ModelChoice::One(model),
        small_model: None,
        answer: ReplyFormat::Text,
        limits: Limits::default(),
        finish_checks: Vec::new(),
        secrets: SecretPolicy::Off,
        warnings: Vec::new(),
    }
}
