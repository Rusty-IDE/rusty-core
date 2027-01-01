//! The background jobs of one run.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{started_job::StartedJob, LastingJobs};
use crate::protocol::{
    Job, JobId, JobInfo, JobInput, JobResult, JobStatus, Jobs, RunScope, UnknownJob,
};

/// The real [`Jobs`]. The front door makes one for each run.
///
/// Each job is a task of its own that ends like a tool call. Dropping this stops every job that belongs to the run, so none of
/// them outlives it, whatever happens to the loop. Those that go on after it are kept by [`LastingJobs`].
pub struct BackgroundJobs {
    run: RunScope,
    ended: mpsc::Sender<JobResult>,
    jobs: Mutex<Vec<OfRun>>,
    lasting: LastingJobs,
}

struct OfRun {
    started: StartedJob,
    /// Whether the result is in the inbox.
    delivered: Arc<Mutex<bool>>,
}

impl BackgroundJobs {
    /// The jobs of `run`. The result of each goes to `ended` once, for the run's inbox.
    pub fn new(run: RunScope, ended: mpsc::Sender<JobResult>, lasting: LastingJobs) -> Self {
        Self {
            run,
            ended,
            jobs: Mutex::default(),
            lasting,
        }
    }

    /// The run begins its work, and reads the results of the lasting jobs of its chat from now on.
    pub(crate) fn begin(&self) {
        let chat = self.run.conversation;
        self.lasting.told_to(chat, self.ended.clone());
    }

    fn jobs(&self) -> MutexGuard<'_, Vec<OfRun>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One of the run, or a lasting one of its chat.
    fn find(&self, number: JobId) -> Result<StartedJob, UnknownJob> {
        let is_it = |job: &StartedJob| job.info.job == number;
        let jobs = self.jobs();
        let of_run = jobs.iter().map(|job| &job.started).find(|job| is_it(job));
        if let Some(job) = of_run {
            return Ok(job.clone());
        }
        let mut lasting = self.lasting.of(self.run.conversation).into_iter();
        let lasting = lasting.find(|job| is_it(job.started()));
        let lasting = lasting.map(|job| job.started().clone());
        lasting.ok_or(UnknownJob(number))
    }

    fn start_with_run(&self, number: JobId, job: Job, call: &RunScope) -> JobInfo {
        let cancel = self.run.cancel.child_token();
        let (started, doing) = StartedJob::new(number, job, cancel, &self.run, call);
        let (info, ended) = (started.info.clone(), self.ended.clone());
        let shown = info.clone();
        let delivered = Arc::new(Mutex::new(false));
        self.jobs().push(OfRun {
            started,
            delivered: delivered.clone(),
        });
        tokio::spawn(async move {
            let outcome = doing.work().await;
            deliver(JobResult { info, outcome }, &ended, &delivered).await;
        });
        shown
    }
}

#[async_trait]
impl Jobs for BackgroundJobs {
    fn start(&self, job: Job, scope: &RunScope) -> JobInfo {
        let number = self.lasting.next_number();
        if job.kind.ends_with_run() {
            self.start_with_run(number, job, scope)
        } else {
            self.lasting.start(number, job, &self.run, scope)
        }
    }

    fn running(&self) -> Vec<JobInfo> {
        let jobs = self.jobs();
        let of_run = jobs
            .iter()
            .filter(|job| !*job.delivered.lock().unwrap_or_else(PoisonError::into_inner))
            .map(|job| job.started.info.clone());
        let lasting = self.lasting.of(self.run.conversation).into_iter();
        let lasting = lasting.filter(|job| job.works());
        of_run
            .chain(lasting.map(|job| job.info().clone()))
            .collect()
    }

    async fn status(&self, job: JobId) -> Result<JobStatus, UnknownJob> {
        Ok(self.find(job)?.status())
    }

    fn input(&self, job: JobId) -> Result<Option<Arc<dyn JobInput>>, UnknownJob> {
        Ok(self.find(job)?.input)
    }

    async fn stop(&self, job: JobId) -> Result<(), UnknownJob> {
        let job = self.find(job)?;
        job.cancel();
        job.ended().await;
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
            job.started.cancel();
        }
    }
}
