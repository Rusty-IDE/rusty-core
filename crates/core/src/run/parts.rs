//! What the loop works with. It sees interfaces only, never an implementation.

use std::sync::Arc;

use super::{next::NotSaved, FinishCheck};
use crate::protocol::{
    Clock, ConversationContext, Entry, EventStore, Jobs, Model, ModelRef, Note, Reason, RunEvent,
    RunScope, SubAgents, ToolRunner, UsageMeter,
};

/// Everything a run needs from outside. Made for one run by the front door.
pub struct Parts {
    /// The conversation and what the model sees of it. Holds the request already.
    pub context: Box<dyn ConversationContext>,
    /// The model that works on the run, and what the user said about it.
    pub chosen_model: ModelRef,
    /// The same model, ready to be asked.
    pub model: Arc<dyn Model>,
    /// The tools, with the rules of the pass already applied.
    pub tools: Arc<dyn ToolRunner>,
    /// Starts the reviewer of a goal.
    pub sub_agents: Arc<dyn SubAgents>,
    /// What the tools' small model used since the loop last looked.
    pub used_by_tools: Arc<UsageMeter>,
    /// What its sub-agents used since the loop last looked. Their events name it, so it only counts for the limits.
    pub used_by_agents: Arc<UsageMeter>,
    /// The background jobs of this run.
    pub jobs: Arc<dyn Jobs>,
    /// Where events are saved.
    pub events: Arc<dyn EventStore>,
    /// The finish checks of the pass.
    pub finish_checks: Vec<Arc<dyn FinishCheck>>,
    /// The time, for the run's time limit.
    pub clock: Arc<dyn Clock>,
}

impl Parts {
    /// Saves what happened in the run.
    pub(super) async fn save(&self, event: RunEvent, scope: &RunScope) -> Result<(), NotSaved> {
        self.events.append(scope.run, &event).await?;
        Ok(())
    }

    /// Tells the model something that is not from the user.
    pub(super) async fn advise(
        &mut self,
        name: &str,
        text: String,
        reason: &str,
    ) -> Result<(), NotSaved> {
        let note = Note {
            name: name.into(),
            text,
            reason: Reason::new(reason),
        };
        self.context.record(Entry::Advice(note)).await?;
        Ok(())
    }
}
