//! The tools every project needs: read, list, search and change files, run commands, and check projects.
//!
//! Each tool is a [`TypedTool`](super::TypedTool): it says what it is (`about`), does the work (`run`), and writes what
//! the model reads. `reading`, `searching` and `changing` hold one tool each and what it needs, and `running`
//! holds the three that belong to commands. `checking` holds the three that check a project, and the quick check
//! that follows every change. `investigating`, `debugging`, `repeating`, `finding_commits`,
//! `reading_logs`, `profiling`, `reading_programs`, `reading_plans` and `specifying` hold those that belong to a skill, as does
//! `check_workflow`. `trying_apps` starts apps, and `trying_pages` uses
//! their pages in a browser. `trying_windows` uses the windows of desktop apps. `start_agent` gives questions to other agents, and `ask_user` to the user. `workflow_step` is there only while the chat works on a workflow.
//!
//! Reading and searching ask a small model, when the user has set one, which lines or patterns matter. The expensive
//! model then reads only those. Without a small model, or when it fails, the words of the request decide.

mod answers;
mod ask_user;
mod built_in_tools;
mod changing;
mod check_workflow;
mod checking;
mod debugging;
mod finding_commits;
mod investigating;
mod list_files;
mod patterns;
mod profiling;
mod project_file;
mod reading;
mod reading_logs;
mod reading_plans;
mod reading_programs;
mod repeating;
mod request_words;
mod running;
mod searching;
mod shape;
mod small_model;
mod specifying;
mod start_agent;
mod switch_skill;
mod task_list;
#[cfg(test)]
mod tests;
mod trying_apps;
mod trying_pages;
mod trying_windows;
mod workflow_step;

pub use built_in_tools::BuiltInTools;
pub(crate) use reading::quote_parts;
pub use running::KeptOutputs;
