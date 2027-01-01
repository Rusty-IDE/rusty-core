//! Workflows: work that is repeated, such as a release or an update of libraries.
//!
//! # What it does
//! Reads the workflows of a project from `.rusty/workflows`, one Markdown file each, and writes what the model reads about
//! the open one. The core enforces three things and leaves everything else to the agent:
//! 1. **Order.** The next step opens only when the one before is done. The model reads its text only then.
//! 2. **`- done when:`** The core runs the command itself. What the agent says about it does not count.
//! 3. **`- ask me`.** Only the user can agree, never Auto mode.
//!
//! The parts of it: `workflow_file.rs` reads a file, `find_workflows.rs` reads all of them, and `told.rs` writes for the
//! model. The tool `workflow_step` ends steps, and the finish check
//! `workflow_finished` keeps a run from ending in the middle. The skill `workflow-author` writes such files, and
//! `understood.rs` tells it what the core made of one.
//!
//! # Plans
//! A plan is a file of the same form in `.rusty/plans`, for work that is done once and takes hours. Its steps are milestones.
//! The skill `long-build` writes it, and the user starts it. That is their approval, and no agent can give it. The user starts
//! what the file says at that moment, so an agent cannot make a milestone easier while it builds.
//!
//! We did not give plans a form or an engine of their own, because both would do the same: one part after the other, each
//! proven by commands.
//!
//! Three things happen only at the end of a milestone, because a plan is too long to do without them:
//! - **A review.** An agent that did not build it looks at the result, see `review.rs`. What it finds goes back to the one that builds.
//!   After the third time the user decides. When the reviewer cannot work, the plan goes on, and the report says so.
//! - **A place to go back to.** The files are kept as they are then, see `tools/files/undo/points.rs`.
//! - **A fresh start.** The next milestone begins with the plan, the reports and what the user said, but without the rest. So
//!   the third hour is as cheap and as clear as the first.
//!
//! An app can also hand over the text of a plan that is not in a file. Rusty does that for the tasks of a specified change.
//!
//! # State it owns
//! None. How far a chat is, is worked out from its entries, see [`OpenWorkflow`](crate::protocol::OpenWorkflow). So a
//! run that was stopped goes on at the same step, and undoing a run also takes back its steps.
//!
//! # Why it is built this way
//! - A workflow says what must be true and not how to get there. An agent that meets something unexpected can solve it or
//!   ask, and the step stays open meanwhile.
//! - All steps of a workflow share one conversation, so nothing has to be handed from one agent to the next.
//! - One mistake in a file makes it unusable. A proof that was misread and left out would never be missed.
//!
//! # What we rejected
//! - A graph with an agent, a prompt and a form for each step, as before. A release took 1,100 lines, and a step that
//!   met something its author had not thought of ended the run.
//! - Gates that read a status the model wrote. It could be wrong, and a true one could be written wrongly.
//!
//! # Known weaknesses
//! - Order is about steps, not about commands. An agent can still do something early that belongs to a later step. It does
//!   not know the text of that step, and outside Auto mode the user sees each command.
//! - A proof is only as good as its command. A step without one is shown as not proven.
//! - `{name}` always stands for a value, so Git's `@{upstream}` cannot be used in a proof.
//! - When a plan turns out wrong, its file has to be changed and started again, from the first milestone on. Those that are built
//!   pass their proofs again.
//! - A milestone knows of the earlier ones only what their reports and the files say. The model is told so when it writes a report.
//! - The reviewer is the same model as the one that builds, so it can share a mistake with it.
//! - Going back restores what the tools of the agent changed. What only a command changed stays.
//! - Not built: steps side by side and branches.

mod find_workflows;
mod review;
#[cfg(test)]
mod tests;
mod told;
mod understood;
mod values;
mod workflow_file;

pub(crate) use find_workflows::file_of;
pub use find_workflows::{find_workflows, FoundWorkflows, PLANS_FOLDER, WORKFLOWS_FOLDER};
pub(crate) use review::{milestone_review, Milestone};
pub(crate) use told::{current_step, whole_workflow};
pub(crate) use understood::{not_enforced, understood};
pub(crate) use values::commands_of;
pub(crate) use workflow_file::read_workflow;
