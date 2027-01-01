//! The files of the workspace.
//!
//! Tools see only [`Files`]. There are two kinds: [`DiskFiles`] and, for virtual mode, [`VirtualFiles`]. Each says only
//! what is in a file, which files there are, and how to change them; `file_source.rs` makes [`Files`] from that.
//!
//! `review` holds [`AskingFiles`], which asks the user before much of a file is lost.
//!
//! `undo` keeps the originals of what a run changes, so that all of it can be put back.
//!
//! `chat_changes.rs` keeps the open changes of a chat, of both kinds, until the user decides. `choice.rs` is what the user can decide afterwards, the same for both kinds: which files changed, and what to do with
//! each.
//!
//! `libraries` lets tools read the sources of the libraries a project uses.
//!
//! `walk.rs` finds files, `find_lines.rs` searches in them, and `change_all.rs` makes several changes or none, with
//! `swap.rs`.

mod change_all;
mod chat_changes;
mod choice;
mod disk_files;
mod file_source;
mod find_lines;
mod interface;
mod libraries;
mod open_changes;
mod review;
mod swap;
#[cfg(test)]
mod tests;
mod undo;
mod virtual_files;
mod walk;

pub use chat_changes::ChatChanges;
pub use choice::{ChangedFile, Changes, ChoiceError, Decision, Decisions, Place, Settled, Since};
pub use disk_files::DiskFiles;
pub use interface::{
    ChangeRefused, EntryKind, Expected, FileChange, FileContent, FileError, Files, ListEntry,
    ListQuery, Listing, SearchFor, SearchHit, SearchQuery, SearchResult,
};
pub use libraries::{Libraries, WithLibraries};
pub use open_changes::OpenChanges;
pub use review::AskingFiles;
pub(super) use swap::write_whole;
pub use undo::{Attempt, ChangedBy, Part, PartChoice, RecordingCommands, RecordingFiles};
pub use virtual_files::VirtualFiles;
