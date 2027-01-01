//! What the model can do.
//!
//! # What it does
//! Holds the tools and the one path every call takes: find, permit, read, check, run, report.
//!
//! `built_in` holds the tools themselves, `calls` handles one tool call, `files`, `commands`, `browser` and `jobs` are
//! what tools work with, and the files beside them say how a tool is written and where tools come from.
//!
//! # State it owns
//! None in most tools. Background jobs belong to a run. The full output of commands is kept until the app closes.
//!
//! # Why it is built this way
//! A tool declares its own access, so plan mode blocks a new writing tool without anyone updating a
//! list. Commands are checked when they start, so a tool that finds its command while working is covered too.
//! No tool can avoid the path, because the loop knows only
//! [`ToolRunner`](crate::protocol::ToolRunner).
//!
//! # What we rejected
//! - Apps owning the tools. Each would build its own file and command tools.
//! - Repairing malformed calls. A reply that was cut off could become half a file, and in 36,000 saved calls no
//!   repair would have helped.
//! - Counting repeated bad calls here. The [loop](crate::run) sees every repeat.
//!
//! # Known weaknesses
//! - Tools that still live in the old crates do not declare their access. The adapter holds that list, and a
//!   tool missing from it is refused.
//! - A tool that ignores the stop signal is cut off, and nobody knows what it changed.
//! - Tools that still live in the IDE use its own files and commands and not ours. They move here one at a time.

mod browser;
mod built_in;
mod calls;
mod commands;
mod desktop;
mod files;
mod jobs;
mod tool_environment;
mod tool_source;
mod typed_tool;
mod workspace;
mod wrong_names;

pub use browser::*;
pub(crate) use built_in::quote_parts;
pub use built_in::{BuiltInTools, KeptOutputs};
pub use calls::*;
pub use commands::*;
pub use desktop::*;
pub use files::*;
pub use jobs::{BackgroundJobs, LastingJob, LastingJobs, Told};
pub use tool_environment::{SmallModel, ToolEnvironment, WorkflowWork};
pub use tool_source::{ToolSource, ToolSourceError};
pub use typed_tool::{ToolAbout, Typed, TypedTool};
pub use workspace::{Workspace, WorkspaceError, WorkspaceFolder};
