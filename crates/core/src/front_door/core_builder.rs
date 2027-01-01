//! Puts a core together.

use std::sync::Arc;

use super::{announced_events::AnnouncedEvents, parts::CoreParts, Core, Stores};
use crate::{
    analysis::{AnalysisTools, ProjectAnalysis},
    context::{
        conversation::OldChats,
        parts::{PersonalEdit, Texts},
        Contexts,
    },
    models::{Integration, ModelCatalog},
    protocol::{Clock, Credentials, Host, Reason, SystemClock, WorkRater},
    run::{CasesClosed, FinishCheck, NoFailedCheck, TasksDone, TasksNotDropped, WorkflowFinished},
    session::{ActiveRuns, RememberingApprover},
    tools::{BuiltInTools, LastingJobs, ToolSource, WorkspaceFolder},
};

/// Builds a [`Core`]. What is required goes into `new`, so a core without it cannot be built.
///
/// The tools and finish checks of the core are always there.
pub struct CoreBuilder {
    host: Arc<dyn Host>,
    credentials: Arc<dyn Credentials>,
    stores: Stores,
    workspace: WorkspaceFolder,
    integrations: Vec<Arc<dyn Integration>>,
    old_chats: Option<Arc<dyn OldChats>>,
    tools: Vec<Arc<dyn ToolSource>>,
    analysis: Option<Arc<dyn ProjectAnalysis>>,
    rater: Option<Arc<dyn WorkRater>>,
    finish_checks: Vec<Arc<dyn FinishCheck>>,
    edits: Vec<PersonalEdit>,
    clock: Arc<dyn Clock>,
}

impl CoreBuilder {
    /// Starts with what every core needs.
    pub fn new(
        host: Arc<dyn Host>,
        credentials: Arc<dyn Credentials>,
        stores: Stores,
        workspace: WorkspaceFolder,
    ) -> Self {
        Self {
            host,
            credentials,
            stores,
            workspace,
            integrations: Vec::new(),
            old_chats: None,
            tools: vec![Arc::new(BuiltInTools)],
            analysis: None,
            rater: None,
            finish_checks: vec![
                Arc::new(CasesClosed::default()),
                Arc::new(NoFailedCheck::default()),
                Arc::new(TasksDone::default()),
                Arc::new(TasksNotDropped::default()),
                Arc::new(WorkflowFinished::default()),
            ],
            edits: Vec::new(),
            clock: Arc::new(SystemClock),
        }
    }

    /// Adds the models of a provider.
    pub fn integration(mut self, integration: Arc<dyn Integration>) -> Self {
        self.integrations.push(integration);
        self
    }

    /// Sets where chats from before this core are found. Optional.
    pub fn old_chats(mut self, chats: Arc<dyn OldChats>) -> Self {
        self.old_chats = Some(chats);
        self
    }

    /// Adds tools.
    pub fn tools(mut self, source: Arc<dyn ToolSource>) -> Self {
        self.tools.push(source);
        self
    }

    /// Lets runs ask this analysis about the project the core works in: with three tools, and with the finish check
    /// [`CODE_NOT_WORSE`](crate::analysis::CODE_NOT_WORSE). Optional.
    pub fn analysis(mut self, analysis: Arc<dyn ProjectAnalysis>) -> Self {
        self.tools
            .push(Arc::new(AnalysisTools::new(analysis.clone())));
        self.analysis = Some(analysis);
        self
    }

    /// Lets a request say Auto: this rates how hard its work is. Optional; without it the user picks every model.
    pub fn rater(mut self, rater: Arc<dyn WorkRater>) -> Self {
        self.rater = Some(rater);
        self
    }

    /// Adds a check a run can ask for before it finishes.
    pub fn finish_check(mut self, check: Arc<dyn FinishCheck>) -> Self {
        self.finish_checks.push(check);
        self
    }

    /// Uses these texts of the user in place of the built-in ones.
    pub fn personal_edits(mut self, edits: Vec<PersonalEdit>) -> Self {
        self.edits = edits;
        self
    }

    /// Uses another clock than the computer's.
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Checks that the parts fit together.
    pub fn build(self) -> Result<Core, BuildError> {
        let mut problems = self.used_twice();
        let texts = Texts::new(self.edits);
        let texts = texts.map_err(|problem| problems.push(Reason::new(problem.to_string())));
        let (Ok(texts), true) = (texts, problems.is_empty()) else {
            return Err(BuildError { problems });
        };
        let active = ActiveRuns::default();
        let events = Arc::new(AnnouncedEvents {
            store: self.stores.events.clone(),
            active: active.clone(),
        });
        Ok(Core::new(CoreParts {
            user: self.host.clone(),
            approver: Arc::new(RememberingApprover::new(self.host, events.clone())),
            contexts: Arc::new(Contexts::new(self.stores.conversations.clone(), texts)),
            catalog: ModelCatalog::new(self.clock.clone()),
            outputs: Arc::default(),
            lasting_jobs: LastingJobs::default(),
            events,
            active,
            credentials: self.credentials,
            stores: self.stores,
            workspace: self.workspace,
            integrations: self.integrations.into(),
            tools: self.tools,
            analysis: self.analysis,
            rater: self.rater,
            mcp_servers: Default::default(),
            finish_checks: self.finish_checks,
            old_chats: self.old_chats,
            clock: self.clock,
        }))
    }

    /// Two parts with one name. Only one of them would ever be found.
    fn used_twice(&self) -> Vec<Reason> {
        let integrations = self.integrations.iter().map(|part| &part.name().0);
        let checks = self.finish_checks.iter().map(|part| &part.name().0);
        let all = [
            ("integrations", integrations.collect::<Vec<_>>()),
            ("finish checks", checks.collect()),
        ];
        let mut problems = Vec::new();
        for (kind, names) in all {
            for (place, name) in names.iter().enumerate() {
                if names[..place].contains(name) {
                    problems.push(Reason(format!("two {kind} have the name \"{name}\"")));
                }
            }
        }
        problems
    }
}

/// The parts do not fit together.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the core cannot be built: {problems:?}")]
pub struct BuildError {
    /// Every problem, not only the first, such as two finish checks with one name.
    pub problems: Vec<Reason>,
}
