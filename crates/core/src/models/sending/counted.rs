//! Counts what a model uses when nobody reads its replies as part of the chat.

use std::sync::Arc;

use async_trait::async_trait;

use crate::protocol::{
    Detail, EventStore, Model, ModelError, ModelInfo, ModelInput, Reply, RunEvent, RunScope,
    UsageMeter,
};

/// Wraps the small model that tools ask. The loop reads the meter after the tools, so that their models count for the
/// limits and the cost of the run like any other.
///
/// Known weakness: a call that was given up, such as after its time limit, may cost something and is not counted, because
/// providers tell the usage only at the end.
pub struct Counted {
    model: Arc<dyn Model>,
    meter: Arc<UsageMeter>,
    name: String,
    events: Arc<dyn EventStore>,
}

impl Counted {
    /// Records tool requests by call and adds model usage to `meter`.
    pub fn new(
        model: Arc<dyn Model>,
        meter: Arc<UsageMeter>,
        name: String,
        events: Arc<dyn EventStore>,
    ) -> Self {
        Self {
            model,
            meter,
            name,
            events,
        }
    }
}

#[async_trait]
impl Model for Counted {
    fn info(&self) -> &ModelInfo {
        self.model.info()
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        if let Some(call) = &scope.call {
            let event = RunEvent::SmartToolAsked {
                call: call.clone(),
                model: self.name.clone(),
            };
            self.events.append(scope.run, &event).await.map_err(|_| {
                ModelError::Temporary(Detail {
                    text: "could not record the smart-tool request".into(),
                })
            })?;
        }
        let reply = self.model.reply(input, scope).await?;
        self.meter.add(&reply.usage);
        Ok(reply)
    }
}
