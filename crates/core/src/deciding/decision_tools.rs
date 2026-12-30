//! Gives a run the tool that decides.

use std::sync::Arc;

use async_trait::async_trait;

use super::decide_tool::Decide;
use crate::{
    protocol::{Decider, ModelRef, RunScope, Tool},
    tools::{ToolEnvironment, ToolSource, ToolSourceError, Typed},
};

/// The tool of this folder. An app adds it when it has a decider.
pub struct DecisionTools {
    /// Who decides.
    pub decider: Arc<dyn Decider>,
    /// The model it decides with.
    pub model: ModelRef,
    /// From how many percent on a decision counts as sure.
    pub sure: u8,
}

#[async_trait]
impl ToolSource for DecisionTools {
    async fn tools(
        &self,
        environment: &ToolEnvironment,
        _: &RunScope,
    ) -> Result<Vec<Arc<dyn Tool>>, ToolSourceError> {
        let user = environment.user.clone();
        let decide = Decide {
            decider: self.decider.clone(),
            model: self.model.clone(),
            sure: self.sure,
            user: user.can_answer().then_some(user),
            used: environment.used.clone(),
            asked: Default::default(),
        };
        Ok(vec![Arc::new(Typed::new(decide))])
    }
}
