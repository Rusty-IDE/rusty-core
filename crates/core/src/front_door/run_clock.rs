//! Stands still while the user is asked, so that thinking about an answer does not use up the time limit of a run.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use chrono::TimeDelta;

use crate::protocol::{
    Answer, Approval, ApprovalRequest, Approver, AskUser, Clock, Question, RunScope, Timestamp,
};

/// The clock of one run.
pub(super) struct RunClock {
    real: Arc<dyn Clock>,
    waiting: Mutex<Waiting>,
}

#[derive(Default)]
struct Waiting {
    /// How many questions are open.
    questions: u32,
    /// When the first of them was asked.
    since: Timestamp,
    /// How long all earlier ones took.
    before: TimeDelta,
}

impl RunClock {
    pub fn new(real: Arc<dyn Clock>) -> Self {
        Self {
            real,
            waiting: Mutex::default(),
        }
    }

    /// Stops the clock until the result is dropped, also when the run is cancelled in between.
    fn stop(&self) -> Stopped<'_> {
        let mut waiting = self.waiting();
        if waiting.questions == 0 {
            waiting.since = self.real.now();
        }
        waiting.questions += 1;
        Stopped(self)
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Clock for RunClock {
    fn now(&self) -> Timestamp {
        let waiting = self.waiting();
        let now = if waiting.questions > 0 {
            waiting.since
        } else {
            self.real.now()
        };
        now - waiting.before
    }
}

struct Stopped<'a>(&'a RunClock);

impl Drop for Stopped<'_> {
    fn drop(&mut self) {
        let mut waiting = self.0.waiting();
        waiting.questions -= 1;
        if waiting.questions == 0 {
            let took = self.0.real.now() - waiting.since;
            waiting.before += took;
        }
    }
}

/// Asks the user a question while the clock of the run stands still.
pub(super) struct UnhurriedUser {
    pub user: Arc<dyn AskUser>,
    pub clock: Arc<RunClock>,
}

#[async_trait]
impl AskUser for UnhurriedUser {
    fn can_answer(&self) -> bool {
        self.user.can_answer()
    }

    async fn ask(&self, question: Question, scope: &RunScope) -> Option<Answer> {
        let _stopped = self.clock.stop();
        self.user.ask(question, scope).await
    }
}

/// Asks the shared approver while the clock of the run stands still.
pub(super) struct UnhurriedApprover {
    pub approver: Arc<dyn Approver>,
    pub clock: Arc<RunClock>,
}

#[async_trait]
impl Approver for UnhurriedApprover {
    async fn approve(&self, request: ApprovalRequest, scope: &RunScope) -> Approval {
        let _stopped = self.clock.stop();
        self.approver.approve(request, scope).await
    }
}
