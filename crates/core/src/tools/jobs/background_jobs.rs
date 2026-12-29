//! The background jobs of one run.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::last_words::LastWords;
use crate::{
    protocol::{
        Job, JobId, JobInfo, JobResult, JobStatus, Jobs, LiveSender, RunScope, Timeout,
        ToolOutcome, UnknownJob,
    },
    tools::calls::run_in_time,
};

/// The real [`Jobs`]. The front door makes one for each run.
///
/// Each job is a task of its own that ends like a tool call: it can be cancelled, has 10 seconds to end then, and a
/// crash fails only this job. Dropping this stops every job, so none outlives its run, whatever happens to the loop.
pub struct BackgroundJobs {
    run: RunScope,
    ended: mpsc::Sender<JobResult>,
    jobs: Mutex<Vec<Started>>,
}

/// A job that was started. It stays after it ended, so that its result can be read again.
struct Started {
    info: JobInfo,
    cancel: CancellationToken,
    printed: Arc<LastWords>,
    /// `None` while it works.
    outcome: watch::Receiver<Option<ToolOutcome>>,
    /// Whether the result is in the inbox.
    delivered: Arc<Mutex<bool>>,
}

impl BackgroundJobs {
    /// The jobs of `run`. The result of each goes to `ended` once, for the run's inbox.
    pub fn new(run: RunScope, ended: mpsc::Sender<JobResult>) -> Self {
        Self {
            run,
            ended,
            jobs: Mutex::default(),
        }
    }

    fn jobs(&self) -> MutexGuard<'_, Vec<Started>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads one job, without keeping the others waiting.
    fn look_at<T>(&self, job: JobId, look: impl Fn(&Started) -> T) -> Result<T, UnknownJob> {
        let jobs = self.jobs();
        let started = jobs.iter().find(|started| started.info.job == job);
        started.map(look).ok_or(UnknownJob(job))
    }
}

#[async_trait]
impl Jobs for BackgroundJobs {
    fn start(&self, job: Job, scope: &RunScope) -> JobId {
        let mut jobs = self.jobs();
        let number = JobId(
            u32::try_from(jobs.len())
                .unwrap_or(u32::MAX)
                .saturating_add(1),
        );
        let info = JobInfo {
            job: number,
            label: job.label,
            kind: job.kind,
        };
        // Cancelled with the run and not with the call, which is over as soon as the job has started.
        let cancel = self.run.cancel.child_token();
        let printed = Arc::new(LastWords::default());
        let (listening, run) = (printed.clone(), self.run.live.clone());
        let scope = RunScope {
            cancel: cancel.clone(),
            live: LiveSender::new(move |event| {
                listening.listen(&event);
                run.send(event);
            }),
            ..scope.clone()
        };

        let (outcome_known, outcome) = watch::channel(None);
        let delivered = Arc::new(Mutex::new(false));
        jobs.push(Started {
            info: info.clone(),
            cancel,
            printed,
            outcome,
            delivered: delivered.clone(),
        });
        let ended = self.ended.clone();
        tokio::spawn(async move {
            let outcome = run_in_time(job.work.run(&scope), Timeout::None, &scope).await;
            outcome_known.send_replace(Some(outcome.clone()));
            deliver(JobResult { info, outcome }, &ended, &delivered).await;
        });
        number
    }

    fn running(&self) -> Vec<JobInfo> {
        let jobs = self.jobs();
        let working = jobs
            .iter()
            .filter(|job| !*job.delivered.lock().unwrap_or_else(PoisonError::into_inner));
        working.map(|job| job.info.clone()).collect()
    }

    async fn status(&self, job: JobId) -> Result<JobStatus, UnknownJob> {
        self.look_at(job, |started| match &*started.outcome.borrow() {
            Some(outcome) => JobStatus::Finished(outcome.clone()),
            None => JobStatus::Running {
                output: started.printed.read(),
            },
        })
    }

    async fn stop(&self, job: JobId) -> Result<(), UnknownJob> {
        let mut outcome = self.look_at(job, |started| {
            started.cancel.cancel();
            started.outcome.clone()
        })?;
        // It fails only when the task is gone, and then the job is over too.
        drop(outcome.wait_for(Option::is_some).await);
        Ok(())
    }
}

/// Puts the result into the inbox. Who asks whether it is there waits until both are true.
async fn deliver(result: JobResult, inbox: &mpsc::Sender<JobResult>, delivered: &Mutex<bool>) {
    let room = inbox.reserve().await;
    let mut delivered = delivered.lock().unwrap_or_else(PoisonError::into_inner);
    // Nobody reads it when the run is already over.
    if let Ok(room) = room {
        room.send(result);
    }
    *delivered = true;
}

impl Drop for BackgroundJobs {
    fn drop(&mut self) {
        for job in self.jobs().iter() {
            job.cancel.cancel();
        }
    }
}
