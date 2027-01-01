//! Tries again when that can help.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use chrono::TimeDelta;
use tokio::time::sleep;

use crate::protocol::{
    Clock, LiveEvent, Model, ModelError, ModelInfo, ModelInput, Reason, Reply, ReplyEvent,
    RunScope, WaitingFor,
};

/// The longest wait a provider may ask for. A subscription that is used up says hours or days. The run then ends, and
/// says when it can go on.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// The wait before the second attempt, when the provider names none. Each later one is four times as long, until the longest.
const FIRST_WAIT: Duration = Duration::from_secs(2);
const LONGEST_USUAL_WAIT: Duration = Duration::from_secs(5 * 60);

/// How long a model is tried again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    /// A few seconds. Then the user hears of it, because they wait for the answer.
    Short,
    /// About a day. For work that goes on while nobody looks, such as a plan: a network that is gone for an hour must not end it.
    Long,
}

impl Patience {
    /// How often a call is made in all.
    fn attempts(self) -> u32 {
        match self {
            Self::Short => 3,
            Self::Long => 290,
        }
    }
}

/// Wraps a model and repeats a call after a temporary problem.
///
/// A new attempt always starts from the beginning, after `ReplyEvent::Restarted`. This is safe for every reply, because
/// tools start only after a reply is complete.
///
/// Rejected: asking the model to continue a broken reply. It works only for plain text and leaves a visible seam.
///
/// Known weakness: what a lost attempt used is not counted, because providers tell it only at the end.
pub struct Retrying {
    model: Arc<dyn Model>,
    clock: Arc<dyn Clock>,
    patience: Patience,
}

impl Retrying {
    /// Repeats the calls of `model`.
    pub fn new(model: Arc<dyn Model>, clock: Arc<dyn Clock>, patience: Patience) -> Self {
        Self {
            model,
            clock,
            patience,
        }
    }

    /// Whether the run was cancelled meanwhile.
    async fn wait(&self, wait: Duration, why: &ModelError, scope: &RunScope) -> bool {
        let until = self.clock.now() + wait;
        let waiting = LiveEvent::Waiting(WaitingFor::Provider { until });
        scope.live.send(waiting);
        let cancelled = tokio::select! {
            () = scope.cancel.cancelled() => true,
            () = sleep(wait) => false,
        };
        scope.live.send(LiveEvent::WaitOver);
        let reason = Reason::new(why.to_string());
        let again = LiveEvent::Reply(ReplyEvent::Restarted { reason });
        scope.live.send(again);
        cancelled
    }

    /// The user can wait longer than a run. So they are told until when.
    fn given_up(&self, error: ModelError) -> ModelError {
        let ModelError::RateLimited {
            retry_after: Some(wait),
        } = error
        else {
            return error;
        };
        let wait = TimeDelta::from_std(wait).ok();
        let until = wait.and_then(|wait| self.clock.now().checked_add_signed(wait));
        ModelError::UsedUp { until }
    }
}

#[async_trait]
impl Model for Retrying {
    fn info(&self) -> &ModelInfo {
        self.model.info()
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let mut attempt = 1;
        loop {
            let error = match self.model.reply(input, scope).await {
                Err(error) => error,
                done => return done,
            };
            let wait = wait_after(&error, attempt).filter(|_| attempt < self.patience.attempts());
            let Some(wait) = wait else {
                return Err(self.given_up(error));
            };
            if self.wait(wait, &error, scope).await {
                return Err(ModelError::Cancelled);
            }
            attempt += 1;
        }
    }
}

/// How long to wait before the next attempt. `None` when another one cannot help.
fn wait_after(error: &ModelError, attempt: u32) -> Option<Duration> {
    let usual = FIRST_WAIT.saturating_mul(4_u32.saturating_pow(attempt - 1));
    let usual = usual.min(LONGEST_USUAL_WAIT);
    match error {
        ModelError::RateLimited { retry_after } => {
            let is_short = retry_after.is_none_or(|wait| wait <= LONGEST_WAIT);
            is_short.then(|| retry_after.unwrap_or(usual))
        }
        ModelError::Temporary(_) => Some(usual),
        ModelError::SignInNeeded
        | ModelError::UsedUp { .. }
        | ModelError::WindowFull { .. }
        | ModelError::ModelNotAvailable(_)
        | ModelError::BadRequest(_)
        | ModelError::BadReply(_)
        | ModelError::Blocked(_)
        | ModelError::Cancelled => None,
    }
}
