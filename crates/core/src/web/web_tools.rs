//! Gives a run the web tools.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    pages::{is_public, PageReader, WebFetch},
    searching::{SearchService, WebSearch},
};
use crate::{
    protocol::{RunScope, Tool},
    tools::{ToolEnvironment, ToolSource, ToolSourceError, Typed},
};

/// The tools of this folder. An app adds them with the search services it has.
pub struct WebTools {
    services: Vec<Arc<dyn SearchService>>,
}

impl WebTools {
    /// Asks the services in this order until one answers.
    pub fn new(services: Vec<Arc<dyn SearchService>>) -> Self {
        Self { services }
    }
}

#[async_trait]
impl ToolSource for WebTools {
    async fn tools(
        &self,
        environment: &ToolEnvironment,
        _: &RunScope,
    ) -> Result<Vec<Arc<dyn Tool>>, ToolSourceError> {
        let pages = PageReader::new(is_public).map_err(|problem| ToolSourceError::Unavailable {
            source_name: "the web".into(),
            problem,
        })?;
        Ok(vec![
            Arc::new(Typed::new(WebSearch::new(self.services.clone()))),
            Arc::new(Typed::new(WebFetch::new(
                pages,
                environment.outputs.clone(),
                environment.small_model.reading.clone(),
            ))),
        ])
    }
}
