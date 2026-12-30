//! What an analysis of the project knows.
//!
//! # What it does
//! Gives a run four tools, and each answers one question. `repo_context`: what is this, and is it risky to touch?
//! `blast_radius`: how far does a change reach? `repo_health`: is the code better or worse now?
//! `infra_map`: how does the infrastructure hang together? Only the skill `infrastructure` shows that one.
//! With a score, it says whether all of the code reaches it. The reviewer of a goal decides with that.
//!
//! It also checks before a run ends that the changed code did not get worse, see `CodeNotWorse`.
//!
//! # State it owns
//! None. The app keeps the analysis.
//!
//! # Why it is built this way
//! - The core does not analyse. The app needs the same analysis for its own pages, and nothing should be analysed twice, so
//!   it answers through [`ProjectAnalysis`]. Without an app that can, the tools are not offered.
//! - One tool for each question, not one tool for each kind of data. The old core had five tools with overlapping answers, and models
//!   often called two of them for the same file.
//! - Answers are short text and not data, because only the model reads them.
//!
//! - The check compares with the files as they were when the work began, not with the last commit. Otherwise the agent
//!   would have to answer for what the user has not committed yet.
//!
//! # What we rejected
//! - Moving the analysis into the core. It works, and nobody has to read it to understand how a run works.
//! - A tool that reads one function. `read_file` does that, also for drafts and without an app.
//!
//! # Known weaknesses
//! - The first question about a project can take most of a minute, because everything is analysed then.
//! - The check does not know why code became more complex. It tells the agent once, and the agent may explain it.
//! - "Who uses this" comes from imports and the sources of infrastructure modules, and for a name from its word in the text. What is only connected while the program runs is not seen.
//! - In virtual mode, the analysis sees the files without the drafts. The answer says so.

mod analysis_tools;
mod code_not_worse;
mod project_analysis;
mod repo_tools;
#[cfg(test)]
mod tests;

pub(crate) use analysis_tools::AnalysisTools;
pub(crate) use code_not_worse::CodeNotWorse;
pub use code_not_worse::CODE_NOT_WORSE;
pub use project_analysis::{AnalysisProblem, ProjectAnalysis};
