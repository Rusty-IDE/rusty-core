//! Everything a tool may use of the world around it.

use std::sync::Arc;

use super::{KeptOutputs, Workspace};
use crate::protocol::{
    Approver, AskUser, Jobs, Model, OpenWorkflow, Skill, SkillName, SubAgents, UsageMeter,
    WayOfWorking,
};

/// What the tools of one run work with. The front door makes it for each run.
///
/// A tool takes what it needs when it is created and has no other way to reach it. What is not here, such as
/// approving an action or reading a credential, no tool can do.
#[derive(Clone)]
pub struct ToolEnvironment {
    /// The files and commands. Both already ask the user where that is needed.
    pub workspace: Workspace,
    /// The full output of the commands of all chats. The same for every run, until the app closes.
    pub outputs: Arc<KeptOutputs>,
    /// Background work of this run.
    pub jobs: Arc<dyn Jobs>,
    /// Asks the user a question. Whether something is allowed is asked by files and commands, and no tool can answer it.
    pub user: Arc<dyn AskUser>,
    /// Starts agents that work on a part of the task.
    pub sub_agents: Arc<dyn SubAgents>,
    /// A small, cheap model for the tools that choose what matters.
    pub small_model: SmallModel,
    /// Counts what tools use of a service that is paid by use, for the limits and the cost of the run.
    pub used: Arc<UsageMeter>,
    /// The skills the model can open.
    pub skills: Vec<Skill>,
    /// In which order they follow each other.
    pub ways: Vec<WayOfWorking>,
    /// The skill the user chose.
    pub chosen_skill: SkillName,
    /// The workflow the chat works on.
    pub workflow: Option<WorkflowWork>,
}

/// The small model, for each tool that may ask it. `None` when the user has not set one, or does not want it there; the
/// tool then works without it. Its input passes the secret scan like any other, and what it uses is counted for the run.
#[derive(Clone, Default)]
pub struct SmallModel {
    /// Chooses the parts of long files.
    pub reading: Option<Arc<dyn Model>>,
    /// Turns a request into what to search for.
    pub searching: Option<Arc<dyn Model>>,
    /// Chooses the parts of long web pages.
    pub web: Option<Arc<dyn Model>>,
    /// Chooses the parts of the output of commands.
    pub outputs: Option<Arc<dyn Model>>,
}

/// What it takes to go through a workflow.
#[derive(Clone)]
pub struct WorkflowWork {
    /// The workflow, and how far it is when the run starts.
    pub open: OpenWorkflow,
    /// Asks the user whether a step may end. It cannot answer by itself.
    pub approver: Arc<dyn Approver>,
}
