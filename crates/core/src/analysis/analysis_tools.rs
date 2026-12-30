//! Gives a run the tools that ask the analysis.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    repo_tools::{Asking, BlastRadius, InfraMap, RepoContext, RepoHealth},
    ProjectAnalysis,
};
use crate::{
    protocol::{RunScope, Tool},
    tools::{ToolEnvironment, ToolSource, ToolSourceError, Typed},
};

/// The tools of this folder. An app adds them when it can analyse projects.
pub struct AnalysisTools {
    analysis: Arc<dyn ProjectAnalysis>,
}

impl AnalysisTools {
    /// Tools that ask this analysis. It must be about the project the core works in.
    pub fn new(analysis: Arc<dyn ProjectAnalysis>) -> Self {
        Self { analysis }
    }
}

#[async_trait]
impl ToolSource for AnalysisTools {
    async fn tools(
        &self,
        environment: &ToolEnvironment,
        _: &RunScope,
    ) -> Result<Vec<Arc<dyn Tool>>, ToolSourceError> {
        let asking = Asking {
            analysis: self.analysis.clone(),
            changes_are_drafts: environment.workspace.changes.are_drafts(),
        };
        Ok(vec![
            Arc::new(Typed::new(RepoContext(asking.clone()))),
            Arc::new(Typed::new(BlastRadius(asking.clone()))),
            Arc::new(Typed::new(RepoHealth(asking.clone()))),
            Arc::new(Typed::new(InfraMap(asking))),
        ])
    }
}
