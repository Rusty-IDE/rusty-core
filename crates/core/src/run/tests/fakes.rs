//! The parts of a run, without a provider or a disk.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use serde_json::json;

use crate::protocol::{
    Abilities, AgentAnswer, AgentNotStarted, AskedBy, BuildReport, BuiltInput, CallDecision,
    CallOrder, Clock, CompactionReport, ContextError, ConversationContext, Entry, EventStore,
    HistoryItem, InputRequest, Model, ModelError, ModelInfo, ModelInput, ModelName, Reason,
    Refusal, Reply, ReplySettings, RunEvent, RunId, RunScope, RunSummary, SavedEvent, Sequence,
    StoreError, SubAgents, Timestamp, Tokens, TooLong, ToolArguments, ToolCall, ToolCallRequest,
    ToolName, ToolOutcome, ToolRunner, ToolSpec,
};

/// What happened, in order and by all parts, as short lines.
pub type Log = Arc<Mutex<Vec<String>>>;

pub fn note(log: &Log, line: impl Into<String>) {
    log.lock().expect("no test panics here").push(line.into());
}

pub type Turn = Box<dyn FnOnce(&RunScope) -> Result<Reply, ModelError> + Send>;

/// A reviewer that gives one answer after the other. Nothing else asks it.
#[derive(Default)]
pub struct FakeReviewer {
    pub answers: Mutex<VecDeque<Result<AgentAnswer, AgentNotStarted>>>,
    /// What it was asked.
    pub tasks: Mutex<Vec<String>>,
}

#[async_trait]
impl SubAgents for FakeReviewer {
    async fn run(&self, task: String, _: &RunScope) -> Result<AgentAnswer, AgentNotStarted> {
        self.tasks.lock().expect("no test panics here").push(task);
        let mut answers = self.answers.lock().expect("no test panics here");
        answers.pop_front().expect("the test has an answer")
    }
}

/// Gives one answer after the other.
pub struct ScriptedModel {
    info: ModelInfo,
    turns: Mutex<VecDeque<Turn>>,
}

impl ScriptedModel {
    pub fn new(turns: Vec<Turn>) -> Self {
        let info = ModelInfo {
            name: ModelName("big".into()),
            label: "Big".into(),
            context_window: Tokens(100_000),
            max_output: Tokens(8_000),
            can: Abilities::default(),
            efforts: Vec::new(),
            route: None,
        };
        let turns = Mutex::new(turns.into());
        Self { info, turns }
    }
}

#[async_trait]
impl Model for ScriptedModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn reply(&self, _: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let turn = self.turns.lock().expect("no test panics here").pop_front();
        turn.expect("the run asks no more than expected")(scope)
    }
}

/// How an input was asked for.
pub type Asked = (Option<TooLong>, ReplySettings);

/// Keeps the conversation in memory.
pub struct FakeContext {
    pub entries: Arc<Mutex<Vec<Entry>>>,
    pub asked: Arc<Mutex<Vec<Asked>>>,
    pub compaction: Option<CompactionReport>,
    pub problem: Option<ContextError>,
    pub log: Log,
}

#[async_trait]
impl ConversationContext for FakeContext {
    async fn record(&mut self, entry: Entry) -> Result<(), ContextError> {
        note(&self.log, "entry");
        self.entries
            .lock()
            .expect("no test panics here")
            .push(entry);
        Ok(())
    }

    async fn next_input(
        &mut self,
        request: InputRequest<'_>,
        scope: &RunScope,
    ) -> Result<BuiltInput, ContextError> {
        let mut asked = self.asked.lock().expect("no test panics here");
        asked.push((request.too_long, request.settings.clone()));
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        let entries = self.entries.lock().expect("no test panics here");
        let history = entries.iter().cloned().map(HistoryItem::Entry).collect();
        let input = ModelInput {
            instructions: Vec::new(),
            tools: request.tools.to_vec(),
            history,
            changing: Vec::new(),
            settings: request.settings,
            cache_key: scope.conversation,
            asked_by: AskedBy::Agent,
        };
        let report = BuildReport {
            parts: Vec::new(),
            total: Tokens(1),
            window: Tokens(100),
            changed: Vec::new(),
        };
        Ok(BuiltInput {
            input,
            report,
            compaction: self.compaction.clone(),
        })
    }
}

/// Keeps the events in memory. Fails from the `breaks_at`th on.
#[derive(Default)]
pub struct FakeEvents {
    pub saved: Mutex<Vec<RunEvent>>,
    pub breaks_at: Option<usize>,
    pub log: Log,
}

#[async_trait]
impl EventStore for FakeEvents {
    async fn append(&self, _: RunId, event: &RunEvent) -> Result<SavedEvent, StoreError> {
        let mut saved = self.saved.lock().expect("no test panics here");
        if self.breaks_at.is_some_and(|at| saved.len() >= at) {
            return Err(StoreError::Unavailable("the disk is full".into()));
        }
        note(&self.log, "event");
        saved.push(event.clone());
        Ok(SavedEvent {
            sequence: Sequence(saved.len() as u64),
            at: Timestamp::UNIX_EPOCH,
            event: event.clone(),
        })
    }

    async fn read(&self, _: RunId, _: Sequence) -> Result<Vec<SavedEvent>, StoreError> {
        Ok(Vec::new())
    }

    async fn runs(&self) -> Result<Vec<RunSummary>, StoreError> {
        Ok(Vec::new())
    }
}

/// A clock that moves only when a test says so.
pub struct FakeClock(Mutex<Timestamp>);

impl Default for FakeClock {
    fn default() -> Self {
        Self(Mutex::new(Timestamp::UNIX_EPOCH))
    }
}

impl FakeClock {
    pub fn forward(&self, time: Duration) {
        *self.0.lock().expect("no test panics here") += time;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        *self.0.lock().expect("no test panics here")
    }
}

pub type Work = Box<dyn Fn(&ToolCall, &RunScope) -> ToolOutcome + Send + Sync>;

/// Tools named `read…` run together, those named `no…` are refused, and any other runs alone.
pub struct FakeTools {
    pub work: Work,
    pub log: Log,
}

#[async_trait]
impl ToolRunner for FakeTools {
    fn specs(&self, _: &[ToolName]) -> Vec<ToolSpec> {
        Vec::new()
    }

    fn decide(&self, request: &ToolCallRequest, _: &[ToolName]) -> CallDecision {
        if request.name.starts_with("no") {
            return CallDecision::Refuse(Refusal {
                reason: Reason::new("not allowed"),
                text: "use another tool".into(),
            });
        }
        let ToolArguments::Json(arguments) = &request.arguments else {
            panic!("the tests send only JSON");
        };
        CallDecision::Run(ToolCall {
            call: request.call.clone(),
            tool: ToolName(request.name.clone()),
            arguments: arguments.clone(),
        })
    }

    fn order(&self, call: &ToolCall) -> CallOrder {
        if call.tool.0.starts_with("read") {
            CallOrder::Together
        } else {
            CallOrder::Alone
        }
    }

    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome {
        note(&self.log, format!("start {}", call.tool.0));
        // The first of several takes the longest.
        let rest = call.arguments.get("rest").unwrap_or(&json!(0)).as_u64();
        tokio::time::sleep(Duration::from_millis(rest.unwrap_or(0))).await;
        note(&self.log, format!("end {}", call.tool.0));
        (self.work)(&call, scope)
    }
}
