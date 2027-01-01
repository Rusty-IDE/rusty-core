//! Sets up a run and shows what came of it.

use std::sync::{Arc, Mutex};

use serde_json::json;
use tokio::sync::mpsc;
use uuid::Uuid;

pub use super::fakes::Turn;
use super::fakes::{
    note, Asked, FakeClock, FakeContext, FakeEvents, FakeReviewer, FakeTools, Log, ScriptedModel,
    Work,
};
use crate::{
    protocol::{
        CallId, CompactionReport, ContextError, CredentialName, Entry, Fact, FileVersion,
        IntegrationName, Job, JobKind, JobWork, Jobs, MessageId, MessagePart, Model, ModelError,
        ModelName, ModelRef, Reply, ReplyPart, RunEvent, RunPass, RunScope, StopReason,
        ToolArguments, ToolCallRequest, ToolOutcome, Usage, UsageMeter, UserMessage,
    },
    run::{run, FinishCheck, Inbox, InboxMessage, InboxSender, Parts, RunEnd},
    test_support::{pass, path, run_scope},
    tools::BackgroundJobs,
};

/// Everything one test can set, and what it can look at afterwards.
pub struct Bench {
    pub pass: RunPass,
    pub chosen_model: ModelRef,
    pub scope: RunScope,
    pub app: InboxSender,
    pub jobs: Arc<BackgroundJobs>,
    pub used_by_tools: Arc<UsageMeter>,
    pub used_by_agents: Arc<UsageMeter>,
    pub clock: Arc<FakeClock>,
    pub checks: Vec<Arc<dyn FinishCheck>>,
    pub reviewer: Arc<FakeReviewer>,
    pub work: Work,
    pub events_break_at: Option<usize>,
    pub context_problem: Option<ContextError>,
    pub compaction: Option<CompactionReport>,
    pub log: Log,
    inbox: Inbox,
}

/// What a run left behind.
pub struct Seen {
    pub end: RunEnd,
    pub entries: Vec<Entry>,
    pub events: Vec<RunEvent>,
    pub asked: Vec<Asked>,
}

pub fn bench() -> Bench {
    let scope = run_scope();
    let (app, from_app) = mpsc::channel(10);
    let (ended, from_jobs) = mpsc::channel(10);
    Bench {
        pass: pass(model_ref()),
        jobs: Arc::new(BackgroundJobs::new(
            scope.clone(),
            ended,
            Default::default(),
        )),
        chosen_model: model_ref(),
        used_by_tools: Arc::default(),
        used_by_agents: Arc::default(),
        scope,
        app,
        clock: Arc::default(),
        checks: Vec::new(),
        reviewer: Arc::default(),
        work: Box::new(|call, _| done(&format!("{} worked", call.tool.0))),
        events_break_at: None,
        context_problem: None,
        compaction: None,
        log: Log::default(),
        inbox: Inbox::new(from_app, from_jobs),
    }
}

impl Bench {
    /// Works on "do it" with a model that gives these answers.
    pub async fn run(self, turns: Vec<Turn>) -> Seen {
        let entries = Arc::new(Mutex::new(vec![Entry::User(message("do it"))]));
        let asked = Arc::new(Mutex::default());
        let events = Arc::new(FakeEvents {
            breaks_at: self.events_break_at,
            log: self.log.clone(),
            ..FakeEvents::default()
        });
        let model: Arc<dyn Model> = Arc::new(ScriptedModel::new(turns));
        let context = FakeContext {
            entries: entries.clone(),
            asked: asked.clone(),
            compaction: self.compaction,
            problem: self.context_problem,
            log: self.log.clone(),
        };
        let parts = Parts {
            context: Box::new(context),
            chosen_model: self.chosen_model,
            model,
            tools: Arc::new(FakeTools {
                work: self.work,
                log: self.log,
            }),
            sub_agents: self.reviewer,
            used_by_tools: self.used_by_tools,
            used_by_agents: self.used_by_agents,
            jobs: self.jobs,
            events: events.clone(),
            finish_checks: self.checks,
            clock: self.clock,
        };
        let end = run(self.pass, message("do it"), self.inbox, parts, self.scope).await;
        Seen {
            end,
            entries: content(&entries),
            events: content(&events.saved),
            asked: content(&asked),
        }
    }
}

fn content<T: Clone>(kept: &Mutex<T>) -> T {
    kept.lock().expect("no test panics here").clone()
}

impl Seen {
    /// The conversation after the request, one short line for each entry.
    pub fn told(&self) -> Vec<String> {
        self.entries.iter().skip(1).map(line).collect()
    }
}

fn line(entry: &Entry) -> String {
    match entry {
        Entry::User(message) => {
            let MessagePart::Text(text) = &message.parts[0];
            format!("user: {text}")
        }
        Entry::Reply(reply) => {
            let calls = reply.tool_calls().into_iter().map(|call| call.name);
            let calls: Vec<_> = calls.collect();
            format!("reply: {}{}", reply.text(), calls.join(","))
        }
        Entry::ToolResult { call, outcome } => format!("{}: {}", call.0, text_of(outcome)),
        Entry::JobFinished(job) => format!("job {}: {}", job.info.label, text_of(&job.outcome)),
        Entry::Advice(note) => format!("advice {}: {}", note.name, note.text),
        Entry::Goal(change) => format!("goal: {change:?}"),
        Entry::SkillChosen(_)
        | Entry::WorkflowStarted(_)
        | Entry::WorkflowLeft
        | Entry::Undone(_)
        | Entry::CarriedOver(_) => {
            panic!("the loop adds none: {entry:?}")
        }
    }
}

fn text_of(outcome: &ToolOutcome) -> &str {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => "stopped",
    }
}

pub fn done(text: &str) -> ToolOutcome {
    done_with(text, Vec::new())
}

pub fn done_with(text: &str, facts: Vec<Fact>) -> ToolOutcome {
    ToolOutcome::Done {
        text: text.into(),
        facts,
    }
}

pub fn changed(name: &str) -> Fact {
    Fact::FileChanged {
        path: path(name),
        version: FileVersion("1".into()),
    }
}

pub fn message(text: &str) -> UserMessage {
    UserMessage {
        parts: vec![MessagePart::Text(text.into())],
    }
}

pub fn from_user(number: u128, text: &str) -> InboxMessage {
    InboxMessage::User(MessageId(Uuid::from_u128(number)), message(text))
}

/// The model says this and is done.
pub fn says(text: &str) -> Turn {
    ends_with(text, &[], StopReason::Finished)
}

/// The model asks for these tools. The calls are named `c1`, `c2` and so on.
pub fn calls(names: &[&str]) -> Turn {
    ends_with("", names, StopReason::ToolCalls)
}

pub fn ends_with(text: &str, names: &[&str], stop: StopReason) -> Turn {
    let reply = reply(text, names, stop);
    Box::new(|_| Ok(reply))
}

pub fn reply(text: &str, names: &[&str], stop: StopReason) -> Reply {
    let call = |(number, name): (usize, &&str)| {
        ReplyPart::ToolCall(ToolCallRequest {
            call: CallId(format!("c{}", number + 1)),
            name: (*name).into(),
            // The first takes the longest.
            arguments: ToolArguments::Json(json!({ "rest": 30 - 10 * number.min(3) })),
        })
    };
    let mut parts = vec![ReplyPart::Text(text.into())];
    parts.extend(names.iter().enumerate().map(call));
    Reply {
        parts,
        stop,
        usage: Usage::default(),
        keep: None,
    }
}

pub fn fails(error: ModelError) -> Turn {
    Box::new(|_| Err(error))
}

/// A job that ends when it is told to, or when it is stopped.
pub struct Waits(pub tokio::sync::oneshot::Receiver<ToolOutcome>);

#[async_trait::async_trait]
impl JobWork for Waits {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        tokio::select! {
            Ok(outcome) = self.0 => outcome,
            () = scope.cancel.cancelled() => ToolOutcome::Stopped { facts: vec![changed("by-job")] },
        }
    }
}

/// Starts a job in the background of the bench. What is returned ends it.
pub fn start_job(
    bench: &Bench,
    label: &str,
    kind: JobKind,
) -> tokio::sync::oneshot::Sender<ToolOutcome> {
    let (end, ended) = tokio::sync::oneshot::channel();
    let job = Job {
        label: label.into(),
        kind,
        work: Box::new(Waits(ended)),
        input: None,
    };
    bench.jobs.start(job, &bench.scope);
    note(&bench.log, "job");
    end
}

pub fn model_ref() -> ModelRef {
    ModelRef {
        integration: IntegrationName("provider".into()),
        model: ModelName("big".into()),
        credential: CredentialName("key".into()),
        effort: None,
    }
}
