//! A core with a real database and real files, a model that follows a script, and a user who answers.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use tempfile::TempDir;
use uuid::Uuid;

pub use super::script::{change, integration, integration_named, run_program, Script, Turn};
use crate::{
    front_door::{Core, CoreBuilder, RunHandle, StartError, Stores},
    protocol::{
        Answer, AnsweredBy, Approval, ApprovalAnswer, ApprovalRequest, AskUser, ConversationId,
        Host, IntegrationName, MessagePart, ModelChoice, ModelName, ModelRef, Question, RunEvent,
        RunScope, SystemClock, Update, UserMessage,
    },
    recipe::{RecipeBuilder, WantedTools},
    storage::Database,
    test_support::{fake_provider::FakeCredentials, model, put},
    tools::WorkspaceFolder,
};

pub const CHAT: ConversationId = ConversationId(Uuid::from_u128(7));

/// Allows everything, after thinking for this long, and writes down what was asked. The first requests get `answers` instead,
/// when there are some.
#[derive(Default)]
pub struct User {
    pub thinks: Duration,
    pub asked: Mutex<Vec<ApprovalRequest>>,
    pub answers: Mutex<VecDeque<ApprovalAnswer>>,
    /// What they say to questions. Without any left, they never answer.
    pub says: Mutex<VecDeque<Answer>>,
    pub questions: Mutex<Vec<Question>>,
    pub is_away: bool,
}

#[async_trait]
impl AskUser for User {
    fn can_answer(&self) -> bool {
        !self.is_away
    }

    async fn ask(&self, question: Question, scope: &RunScope) -> Option<Answer> {
        tokio::time::sleep(self.thinks).await;
        self.questions
            .lock()
            .expect("no crash holds it")
            .push(question);
        let answer = self.says.lock().expect("no crash holds it").pop_front();
        if answer.is_none() {
            scope.cancel.cancelled().await;
        }
        answer
    }
}

#[async_trait]
impl Host for User {
    async fn approve(&self, request: &ApprovalRequest, _: &RunScope) -> ApprovalAnswer {
        tokio::time::sleep(self.thinks).await;
        self.asked
            .lock()
            .expect("no crash holds it")
            .push(request.clone());
        let prepared = self.answers.lock().expect("no crash holds it").pop_front();
        prepared.unwrap_or(ApprovalAnswer {
            approval: Approval::Once,
            by: AnsweredBy::User,
        })
    }
}

pub struct Bench {
    pub folder: TempDir,
    pub database: Database,
    pub script: Arc<Script>,
    pub user: Arc<User>,
    pub core: Core,
}

/// A project with one file, `a.txt`, and a model that does this.
pub fn bench(turns: Vec<Turn>) -> Bench {
    bench_with(User::default(), turns)
}

pub fn bench_with(user: User, turns: Vec<Turn>) -> Bench {
    bench_built(user, turns, |builder| builder)
}

/// With more parts in the core than usual.
pub fn bench_built(
    user: User,
    turns: Vec<Turn>,
    more: impl FnOnce(CoreBuilder) -> CoreBuilder,
) -> Bench {
    let folder = tempfile::tempdir().expect("the system has a folder for this");
    put(folder.path(), "a.txt", "one\n");
    let file = folder.path().join(".rusty/chats/chats.db");
    let database = Database::open(&file, Arc::new(SystemClock)).expect("the folder is ours");
    let script = Script::new(turns);
    let user = Arc::new(user);
    let usual = builder(&folder, &database, user.clone()).integration(integration(&script));
    let core = more(usual).build().expect("the parts fit");
    Bench {
        folder,
        database,
        script,
        user,
        core,
    }
}

pub fn builder(folder: &TempDir, database: &Database, user: Arc<User>) -> CoreBuilder {
    let workspace = WorkspaceFolder::new(folder.path(), None).expect("the folder exists");
    let credentials = Arc::new(FakeCredentials::holding("key"));
    CoreBuilder::new(user, credentials, Stores::from(database.clone()), workspace)
}

pub fn message(text: &str) -> UserMessage {
    UserMessage {
        parts: vec![MessagePart::Text(text.into())],
    }
}

pub fn request(text: &str) -> RecipeBuilder {
    let models = ModelChoice::One(model());
    RecipeBuilder::new(CHAT, message(text), models, WantedTools::Usual)
}

/// Another model than the usual one.
pub fn named(integration: &str, name: &str) -> ModelRef {
    ModelRef {
        integration: IntegrationName(integration.into()),
        model: ModelName(name.into()),
        ..model()
    }
}

impl Bench {
    pub async fn start(&self, text: &str) -> Result<RunHandle, StartError> {
        self.core.start(request(text).build()).await
    }

    /// Works on a request until the end, and tells what was reported.
    pub async fn run(&self, request: RecipeBuilder) -> Vec<RunEvent> {
        let handle = self.core.start(request.build()).await;
        rest(&mut handle.expect("it is let in")).await
    }

    pub fn text(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.path().join(file)).ok()
    }

    /// How the only run of the project ended, as it is saved.
    pub fn saved_outcome(&self) -> String {
        self.saved("outcome")
    }

    /// A column of the only run of the project.
    pub fn saved<T: rusqlite::types::FromSql>(&self, column: &str) -> T {
        let file = self.folder.path().join(".rusty/chats/chats.db");
        let tables = rusqlite::Connection::open(file).expect("it is there");
        let outcome = tables.query_row(&format!("SELECT {column} FROM runs"), [], |row| row.get(0));
        outcome.expect("there is one run")
    }

    /// Whether the changes of the chat can still be undone.
    pub fn has_originals(&self) -> bool {
        let folder = self.folder.path().join(".rusty/chats/changes");
        folder.join(CHAT.0.to_string()).exists()
    }
}

/// Every saved event until the end, whose numbers must have no gaps.
pub async fn rest(handle: &mut RunHandle) -> Vec<RunEvent> {
    let mut events = Vec::new();
    let mut last = None;
    while let Some(update) = handle.next().await {
        if let Update::Saved(saved) = update {
            if let Some(last) = last {
                assert_eq!(saved.sequence.0, last + 1, "{saved:?}");
            }
            last = Some(saved.sequence.0);
            events.push(saved.event);
        }
    }
    events
}

/// Waits until this happened.
pub async fn until(handle: &mut RunHandle, happened: impl Fn(&RunEvent) -> bool) -> RunEvent {
    loop {
        match handle.next().await.expect("it happens before the end") {
            Update::Saved(saved) if happened(&saved.event) => return saved.event,
            Update::Saved(_) | Update::Live(_) => {}
        }
    }
}
