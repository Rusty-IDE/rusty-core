//! What reaches a run while it works.

use tokio::sync::mpsc::{Receiver, Sender};

use crate::protocol::{JobResult, MessageId, UserMessage};

/// Something the app sends to a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxMessage {
    /// Add this to the conversation before the next turn.
    User(MessageId, UserMessage),
    /// Finish the current step, then hold.
    Pause,
    /// Continue.
    Resume,
}

/// Messages of the user and results of background jobs, until the next turn reads them.
///
/// Both come from other tasks, so each has a channel. The steps look into them when they have time.
pub struct Inbox {
    from_app: Receiver<InboxMessage>,
    from_jobs: Receiver<JobResult>,
    messages: Vec<(MessageId, UserMessage)>,
    results: Vec<JobResult>,
    paused: bool,
}

impl Inbox {
    /// Reads from these channels. `from_jobs` is the one [`BackgroundJobs`](crate::tools::BackgroundJobs) writes to.
    pub fn new(from_app: Receiver<InboxMessage>, from_jobs: Receiver<JobResult>) -> Self {
        Self {
            from_app,
            from_jobs,
            messages: Vec::new(),
            results: Vec::new(),
            paused: false,
        }
    }

    /// Takes in everything that has arrived.
    pub(super) fn look(&mut self) {
        while let Ok(message) = self.from_app.try_recv() {
            self.sort(message);
        }
        while let Ok(result) = self.from_jobs.try_recv() {
            self.results.push(result);
        }
    }

    /// Waits until something arrives. Never ends when nobody can send any more, so wait for something else as well.
    pub(super) async fn wait(&mut self) {
        tokio::select! {
            Some(message) = self.from_app.recv() => self.sort(message),
            Some(result) = self.from_jobs.recv() => self.results.push(result),
            else => std::future::pending().await,
        }
    }

    fn sort(&mut self, message: InboxMessage) {
        match message {
            InboxMessage::User(id, message) => self.messages.push((id, message)),
            InboxMessage::Pause => self.paused = true,
            InboxMessage::Resume => self.paused = false,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.results.is_empty()
    }

    pub(super) fn is_paused(&self) -> bool {
        self.paused
    }

    pub(super) fn take_messages(&mut self) -> Vec<(MessageId, UserMessage)> {
        std::mem::take(&mut self.messages)
    }

    pub(super) fn take_results(&mut self) -> Vec<JobResult> {
        std::mem::take(&mut self.results)
    }

    /// Refuses messages and results from now on. One that was sent before is still found by `look`, so none is lost in between.
    pub(super) fn close(&mut self) {
        self.from_app.close();
        self.from_jobs.close();
        self.look();
    }
}

/// The app's end of the inbox.
pub type InboxSender = Sender<InboxMessage>;
