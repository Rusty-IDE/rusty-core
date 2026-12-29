//! What [`context`](crate::context) shares: the conversation, and the reports on what the model saw.

mod conversation_context;
mod entry;
mod report;
mod work_notes;

pub use conversation_context::{
    BuiltInput, ContextDraft, ContextError, ContextSelection, ConversationContext, DraftPart,
    InputRequest, TooLong,
};
pub use entry::{
    Entry, EntryNumber, MessageId, MessagePart, Note, SavedEntry, Undone, UserMessage,
};
pub use report::{
    BuildReport, CompactionMethod, CompactionReport, Origin, PartOutcome, PartReport,
};
pub use work_notes::{FileNote, TaskItem, TaskState, WorkNotes};
