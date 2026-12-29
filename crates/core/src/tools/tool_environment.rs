//! Everything a tool may use of the world around it.

use std::sync::Arc;

use super::{KeptOutputs, Workspace};
use crate::protocol::{
    Approver, AskUser, Jobs, Model, OpenWorkflow, Skill, SkillName, SubAgents, WayOfWorking,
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
    /// A small, cheap model for tools that choose or shorten, such as smart reading. `None` when the user has
    /// not set one; such a tool then works without it. Its input passes the secret scan like any other.
    ///
    /// What it uses is counted for the run.
    pub small_model: Option<Arc<dyn Model>>,
    /// The skills the model can open.
    pub skills: Vec<Skill>,
    /// In which order they follow each other.
    pub ways: Vec<WayOfWorking>,
    /// The skill the user chose.
    pub chosen_skill: SkillName,
    /// The workflow the chat works on.
    pub workflow: Option<WorkflowWork>,
}

/// What it takes to go through a workflow.
#[derive(Clone)]
pub struct WorkflowWork {
    /// The workflow, and how far it is when the run starts.
    pub open: OpenWorkflow,
    /// Asks the user whether a step may end. It cannot answer by itself.
    pub approver: Arc<dyn Approver>,
}
