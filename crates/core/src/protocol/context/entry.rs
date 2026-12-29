//! What a conversation is made of.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::protocol::{
    CallId, GoalChange, JobResult, Reason, Reply, RunId, SkillName, Timestamp, ToolOutcome,
    WorkNotes, Workflow, WorkspacePath,
};

/// A message from the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserMessage {
    /// What the user sent, in order.
    pub parts: Vec<MessagePart>,
}

impl UserMessage {
    /// Everything the user wrote.
    pub fn text(&self) -> String {
        let texts = self.parts.iter();
        let texts: Vec<_> = texts.map(|MessagePart::Text(text)| &text[..]).collect();
        texts.join("\n")
    }
}

/// Identifies a message sent to a run, until it is an entry with a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MessageId(pub Uuid);

/// One part of a message. Only text for now; images and files can be added without changing saved messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessagePart {
    /// What the user wrote.
    Text(String),
}

/// Text the core added to the conversation, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Where the text comes from, such as the name of a finish check.
    pub name: String,
    /// What the model reads.
    pub text: String,
    /// Why it was added, for the build report.
    pub reason: Reason,
}

/// One entry of a conversation, in the order it happened. Entries are added, never changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Entry {
    /// The user wrote something.
    User(UserMessage),
    /// The model replied. A reply the user stopped is here as well, with `StopReason::Stopped`.
    Reply(Reply),
    /// A tool call ended, or was refused.
    ToolResult {
        /// The call this answers.
        call: CallId,
        /// What happened.
        outcome: ToolOutcome,
    },
    /// A background job ended.
    JobFinished(JobResult),
    /// The user chose another skill. Its instructions are in the fixed part of the context.
    SkillChosen(SkillName),
    /// The user started a workflow. Holds all of it, so that a later change of its file does not matter.
    WorkflowStarted(Workflow),
    /// The user gave up the open workflow.
    WorkflowLeft,
    /// Something happened to the goal of the chat.
    Goal(GoalChange),
    /// A watcher or a failed finish check had something to say.
    Advice(Note),
    /// The user undid the work since an entry. The model reads a short note instead of what was undone.
    Undone(Undone),
    /// What was known when an old chat was converted. Its tool results are gone, so this cannot be found from them.
    CarriedOver(Box<WorkNotes>),
}

/// Work that was undone. The entries stay, so the user can still read them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undone {
    /// The first entry that does not count any more. Everything from there to this entry does not.
    pub first: EntryNumber,
    /// Why, such as how the run ended.
    pub why: Reason,
    /// The commands that ran. What they did outside the workspace was not undone.
    pub commands: Vec<String>,
    /// The files that were not put back, because the user wanted to keep them.
    pub left: Vec<WorkspacePath>,
}

/// The place of an entry in its conversation: 1, 2, 3, without gaps. It never changes, so pins and summaries can
/// point to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntryNumber(pub u64);

/// An entry after it was saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedEntry {
    /// Its place.
    pub number: EntryNumber,
    /// When it was saved.
    pub at: Timestamp,
    /// The run that added it. Its events tell the rest. `None` in a converted chat.
    pub run: Option<RunId>,
    /// What happened.
    pub entry: Entry,
}
