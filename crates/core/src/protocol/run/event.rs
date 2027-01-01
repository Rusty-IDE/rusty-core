//! What a run reports: events that are saved, and events that are only shown.

use serde::{Deserialize, Serialize};

use crate::protocol::{
    Approval, ApprovalRequest, BuildReport, CallDecision, CallId, CheckName, CheckReport,
    CompactionReport, ConversationId, Fact, GoalReview, JobInfo, JobResult, MessageId, ModelPick,
    PageNews, Picture, Reason, Rejection, ReplyEvent, RunId, RunPass, StopReason, Timestamp, Usage,
    UserMessage,
};

/// The position of an event in its run: 1, 2, 3, without gaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Sequence(pub u64);

/// An event after it was saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedEvent {
    /// Its position in the run.
    pub sequence: Sequence,
    /// When it was saved.
    pub at: Timestamp,
    /// What happened.
    pub event: RunEvent,
}

/// Something that happened in a run and is saved. Together they explain the run afterwards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RunEvent {
    /// The gatekeeper let the request in.
    LetIn(Box<RunPass>),
    /// The gatekeeper refused the request.
    Rejected(Rejection),
    /// An MCP server the run may use did not work, so the run goes on without its tools.
    ServerMissing {
        /// The name of the server.
        server: String,
        /// Why.
        why: Reason,
    },
    /// A model was picked automatically, at the start or for harder work.
    ModelPicked(ModelPick),
    /// The model's input was built.
    InputBuilt(BuildReport),
    /// The conversation was shortened to fit the model.
    Compacted(CompactionReport),
    /// The model's reply is complete.
    ModelReplied {
        /// What it used.
        usage: Usage,
        /// Why it stopped.
        stop: StopReason,
    },
    /// It was decided what happens to a tool call.
    ToolDecided {
        /// The call.
        call: CallId,
        /// The decision, with its reason.
        decision: CallDecision,
    },
    /// It was answered whether something may be done.
    ApprovalAnswered {
        /// What was asked.
        request: ApprovalRequest,
        /// The answer. It may be no.
        approval: Approval,
        /// Where the answer comes from.
        from: ApprovalSource,
    },
    /// A tool call ended.
    ToolFinished {
        /// The call.
        call: CallId,
        /// What it did, without the pictures it took.
        facts: Vec<Fact>,
        /// When it worked. The event itself may be saved later, because results are saved in the order asked. `None` in
        /// runs from before this was saved.
        #[serde(default)]
        worked: Option<WorkTime>,
    },
    /// A tool started a request to its smart model.
    SmartToolAsked {
        /// The tool call requesting help.
        call: CallId,
        /// The integration and model name, without credentials.
        model: String,
    },
    /// Tools asked the small model, such as for smart search.
    ToolsAskedModel {
        /// What it used for all of them.
        usage: Usage,
    },
    /// The finish checks that apply were done.
    FinishChecked(Vec<CheckReport>),
    /// A reviewer compared the project with the goal. One that did not work is told as `FinishChecked` instead.
    GoalReviewed(GoalReview),
    /// A message sent during the run joined the conversation.
    MessageRead(MessageId),
    /// The run ended before it read these messages. The app gives them back to the user.
    MessagesReturned(Vec<(MessageId, UserMessage)>),
    /// A sub-agent started. It has a run and events of its own.
    AgentStarted {
        /// The tool call that started it.
        call: Option<CallId>,
        /// Its run.
        run: RunId,
        /// Its conversation, to follow it with `Core::active_run`.
        conversation: ConversationId,
        /// Its task.
        task: String,
    },
    /// A sub-agent ended.
    AgentFinished {
        /// Its run.
        run: RunId,
        /// How it ended.
        outcome: RunOutcome,
        /// What it used. It counts for the limits of this run too.
        usage: Usage,
    },
    /// A background job started.
    JobStarted(JobInfo),
    /// A background job ended, or was stopped.
    JobFinished(JobResult),
    /// The run holds until it is resumed.
    Paused,
    /// The run continues.
    Resumed,
    /// The run is over. Always the last event, except after `Rejected`, which ends a run that never started.
    Finished(RunOutcome),
}

impl RunEvent {
    /// Whether the run is over with it.
    pub fn is_last(&self) -> bool {
        matches!(self, Self::Finished(_) | Self::Rejected(_))
    }
}

/// When a tool worked. Waiting for the user's answer is part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkTime {
    /// When it began. Before that it may have waited for the calls before it.
    pub from: Timestamp,
    /// When it ended.
    pub to: Timestamp,
}

/// Where an approval comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalSource {
    /// The user was asked and answered.
    User,
    /// Auto mode was on and answered for the user.
    AutoMode,
    /// Nobody could be asked, so it was refused.
    Nobody,
    /// The user had allowed it for the session.
    Remembered,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunOutcome {
    /// The model finished its work.
    Completed {
        /// Finish checks that still did not pass after the last round. The app must show them. Empty when all is well.
        not_passed: Vec<CheckName>,
    },
    /// The user stopped it.
    Cancelled,
    /// A limit of the pass was reached.
    LimitReached(Reason),
    /// A watcher stopped it, because it made no progress.
    Stopped(Reason),
    /// The provider accepts nothing more for now. The next message goes on with the work.
    UsedUp {
        /// The reason, for people.
        why: Reason,
        /// When it starts again, if the provider says so.
        until: Option<Timestamp>,
    },
    /// Something broke and the run could not continue.
    Failed(Reason),
    /// The app stopped in the middle, so nobody knows how far the last work got. Written afterwards.
    Interrupted,
}

/// Something shown while it happens and not saved. Losing one never changes a result.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveEvent {
    /// A piece of the model's reply.
    Reply(ReplyEvent),
    /// Output of a tool that is still running.
    ToolOutput {
        /// The call.
        call: CallId,
        /// The new output.
        text: String,
    },
    /// A tool took a picture. Its result will hold it too.
    PictureTaken {
        /// The call.
        call: CallId,
        /// The picture.
        picture: Picture,
    },
    /// A tool uses a page.
    Page {
        /// The call.
        call: CallId,
        /// What it does there.
        news: PageNews,
    },
    /// Something the user should know, such as that a password was hidden from the model.
    Warning(Reason),
    /// The run waits for something.
    Waiting(WaitingFor),
    /// It goes on.
    WaitOver,
}

/// What a run waits for, so that a quiet run does not look broken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitingFor {
    /// The conversation is being shortened.
    Compaction,
    /// These jobs, before the run can finish.
    Jobs(Vec<JobInfo>),
    /// The user's answer.
    User,
    /// Another build in the same project.
    OtherBuild,
    /// The provider, until it accepts requests again.
    Provider {
        /// When it will be asked again.
        until: Timestamp,
    },
}

/// Something to show. The one stream every app reads.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// It is saved and can be read again later.
    Saved(SavedEvent),
    /// It is only shown now.
    Live(LiveEvent),
}
