//! A job that was started.

use std::sync::Arc;

use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::last_words::LastWords;
use crate::{
    protocol::{
        Job, JobId, JobInfo, JobInput, JobStatus, JobWork, LiveSender, RunScope, Timeout,
        ToolOutcome,
    },
    tools::calls::run_in_time,
};

/// It stays after it ended, so that its result can be read again. Cheap to share.
#[derive(Clone)]
pub(super) struct StartedJob {
    pub info: JobInfo,
    pub input: Option<Arc<dyn JobInput>>,
    cancel: CancellationToken,
    printed: Arc<LastWords>,
    /// `None` while it works.
    outcome: watch::Receiver<Option<ToolOutcome>>,
}

/// What its task does.
pub(super) struct Doing {
    work: Box<dyn JobWork>,
    scope: RunScope,
    outcome: watch::Sender<Option<ToolOutcome>>,
}

impl StartedJob {
    /// `run` is what it belongs to, and `call` started it. It ends with `cancel` and not with the call, which is over as soon
    /// as the job has started.
    pub fn new(
        number: JobId,
        job: Job,
        cancel: CancellationToken,
        run: &RunScope,
        call: &RunScope,
    ) -> (Self, Doing) {
        let printed = Arc::new(LastWords::default());
        let (listening, live) = (printed.clone(), run.live.clone());
        let scope = RunScope {
            cancel: cancel.clone(),
            live: LiveSender::new(move |event| {
                listening.listen(&event);
                live.send(event);
            }),
            ..call.clone()
        };
        let (known, outcome) = watch::channel(None);
        let started = Self {
            info: JobInfo {
                job: number,
                label: job.label,
                kind: job.kind,
            },
            input: job.input,
            cancel,
            printed,
            outcome,
        };
        let doing = Doing {
            work: job.work,
            scope,
            outcome: known,
        };
        (started, doing)
    }

    /// What it has done so far.
    pub fn status(&self) -> JobStatus {
        if let Some(outcome) = &*self.outcome.borrow() {
            return JobStatus::Finished(outcome.clone());
        }
        let (output, printed) = self.printed.read();
        JobStatus::Running { output, printed }
    }

    pub fn printed(&self) -> String {
        self.printed.read().0
    }

    /// Tells it to stop.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Waits until it has ended. `None` when its task is gone, and then it is over too.
    pub async fn ended(&self) -> Option<ToolOutcome> {
        let mut outcome = self.outcome.clone();
        let ended = outcome.wait_for(Option::is_some).await.ok()?.clone();
        ended
    }
}

impl Doing {
    /// Does the work, like a tool call: it can be cancelled, has 10 seconds to end then, and a crash fails only this job.
    pub async fn work(self) -> ToolOutcome {
        let outcome = run_in_time(self.work.run(&self.scope), Timeout::None, &self.scope).await;
        self.outcome.send_replace(Some(outcome.clone()));
        outcome
    }
}
