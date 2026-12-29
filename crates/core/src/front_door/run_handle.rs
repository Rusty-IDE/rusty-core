//! Follow and steer one run.

use std::{collections::VecDeque, sync::Arc};

use tokio::sync::broadcast::{error::RecvError, Receiver};
use uuid::Uuid;

use crate::{
    protocol::{
        EventStore, MessageId, RunId, RunOutcome, SavedEvent, Sequence, StoreError, Update,
        UserMessage,
    },
    run::InboxMessage,
    session::RunControls,
};

/// A caller's hold on a run. Dropping it does not stop the run; only `cancel` does. A new one comes from
/// `Core::active_run`.
pub struct RunHandle {
    controls: RunControls,
    updates: Receiver<Update>,
    events: Arc<dyn EventStore>,
    /// Saved events that were read from the store and not given out yet.
    missed: VecDeque<SavedEvent>,
    /// The last saved event this handle gave out.
    seen: Sequence,
}

impl RunHandle {
    /// Follows a run from the event after `seen`.
    pub(super) async fn follow(
        controls: RunControls,
        events: Arc<dyn EventStore>,
        seen: Sequence,
    ) -> Result<Self, StoreError> {
        // It listens before it reads, so nothing gets lost in between.
        let updates = controls.updates.subscribe();
        let missed = events.read(controls.run, seen).await?.into();
        Ok(Self {
            controls,
            updates,
            events,
            missed,
            seen,
        })
    }

    /// The run.
    pub fn run(&self) -> RunId {
        self.controls.run
    }

    /// Sends a message to the run. The model reads it at the next turn.
    ///
    /// `MessageRead` with this id tells when. If the run ends before that, `MessagesReturned` gives it back.
    pub async fn send(&self, message: UserMessage) -> Result<MessageId, RunEnded> {
        let id = MessageId(Uuid::new_v4());
        self.tell(InboxMessage::User(id, message)).await?;
        Ok(id)
    }

    /// Lets the current step finish, then holds.
    pub async fn pause(&self) -> Result<(), RunEnded> {
        self.tell(InboxMessage::Pause).await
    }

    /// Continues after a pause.
    pub async fn resume(&self) -> Result<(), RunEnded> {
        self.tell(InboxMessage::Resume).await
    }

    async fn tell(&self, message: InboxMessage) -> Result<(), RunEnded> {
        let told = self.controls.inbox.send(message).await;
        told.map_err(|_| RunEnded)
    }

    /// Stops the run. Tools get a short time to end, so the last event comes a little later. Does nothing when it is
    /// over.
    pub fn cancel(&self) {
        self.controls.cancel.cancel();
    }

    /// The next update, or `None` after the last one. The last one comes when the chat is free, so the next run can start
    /// at once.
    ///
    /// A slow reader may miss live updates, never saved ones: those are then read from the store. Can be called again after
    /// it was cancelled, without losing anything.
    pub async fn next(&mut self) -> Option<Update> {
        loop {
            if let Some(event) = self.missed.front() {
                if event.event.is_last() {
                    self.controls.over().await;
                }
                let event = self.missed.pop_front()?;
                self.seen = event.sequence;
                return Some(Update::Saved(event));
            }
            let update = tokio::select! {
                // First everything that was reported, then the end.
                biased;
                update = self.updates.recv() => update,
                _ = self.controls.over() => Err(RecvError::Closed),
            };
            match update {
                Ok(Update::Live(event)) => return Some(Update::Live(event)),
                Ok(Update::Saved(event)) if event.sequence.0 == self.seen.0 + 1 => {
                    self.missed.push_back(event);
                }
                // It shows a gap, or was read from the store already. When reading fails, the next event shows the gap again.
                Ok(Update::Saved(_)) | Err(RecvError::Lagged(_)) => self.read_missed().await,
                Err(RecvError::Closed) => {
                    self.read_missed().await;
                    if self.missed.is_empty() {
                        return None;
                    }
                }
            }
        }
    }

    async fn read_missed(&mut self) {
        let missed = self.events.read(self.controls.run, self.seen).await;
        self.missed = missed.unwrap_or_default().into();
    }

    /// Waits for the end and says how it ended.
    pub async fn outcome(self) -> RunOutcome {
        self.controls.over().await
    }
}

/// The run is over, so it cannot be steered any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the run is over")]
pub struct RunEnded;
