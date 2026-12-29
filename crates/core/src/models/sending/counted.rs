//! Counts what a model uses when nobody reads its replies as part of the chat.

use std::sync::Arc;

use async_trait::async_trait;

use crate::protocol::{Model, ModelError, ModelInfo, ModelInput, Reply, RunScope, UsageMeter};

/// Wraps the small model that tools ask. The loop reads the meter after the tools, so that their models count for the
/// limits and the cost of the run like any other.
///
/// Known weakness: a call that was given up, such as after its time limit, may cost something and is not counted, because
/// providers tell the usage only at the end.
pub struct Counted {
    model: Arc<dyn Model>,
    meter: Arc<UsageMeter>,
}

impl Counted {
    /// Adds the use of `model` to `meter`.
    pub fn new(model: Arc<dyn Model>, meter: Arc<UsageMeter>) -> Self {
        Self { model, meter }
    }
}

#[async_trait]
impl Model for Counted {
    fn info(&self) -> &ModelInfo {
        self.model.info()
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let reply = self.model.reply(input, scope).await?;
        self.meter.add(&reply.usage);
        Ok(reply)
    }
}
