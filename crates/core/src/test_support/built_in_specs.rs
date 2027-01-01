//! The descriptions of the real tools.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{no_changes, project, run_scope};
use crate::{
    protocol::{
        AgentAnswer, AgentNotStarted, Answer, AskUser, Question, Reason, RunScope, SkillName,
        SubAgents, ToolSpec,
    },
    tools::{
        BackgroundJobs, BuiltInTools, Commands, SmallModel, ToolEnvironment, ToolSource, Workspace,
    },
};

struct NoAgents;

#[async_trait]
impl SubAgents for NoAgents {
    async fn run(&self, _: String, _: &RunScope) -> Result<AgentAnswer, AgentNotStarted> {
        Err(AgentNotStarted(Reason::new("this is a test")))
    }
}

/// Someone who is there but never answers.
struct Silent;

#[async_trait]
impl AskUser for Silent {
    fn can_answer(&self) -> bool {
        true
    }

    async fn ask(&self, _: Question, _: &RunScope) -> Option<Answer> {
        None
    }
}

/// The tools a run gets that can use these commands.
pub async fn built_in_specs(commands: Option<Arc<dyn Commands>>) -> Vec<ToolSpec> {
    let (folder, files) = project(&[]);
    let scope = run_scope();
    let (ended, _) = mpsc::channel(1);
    let environment = ToolEnvironment {
        workspace: Workspace {
            folder: folder.path().into(),
            changes: no_changes(&files),
            files: Arc::new(files),
            commands,
            browser: None,
            desktop: None,
            search_path: None,
        },
        outputs: Arc::default(),
        jobs: Arc::new(BackgroundJobs::new(
            scope.clone(),
            ended,
            Default::default(),
        )),
        user: Arc::new(Silent),
        sub_agents: Arc::new(NoAgents),
        small_model: SmallModel::default(),
        used: Arc::default(),
        skills: Vec::new(),
        ways: Vec::new(),
        chosen_skill: SkillName::usual(),
        workflow: None,
    };
    let tools = BuiltInTools.tools(&environment, &scope).await;
    let tools = tools.expect("they need nothing else");
    tools.iter().map(|tool| tool.spec().clone()).collect()
}
