//! Jobs that go on after the run that started them.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};

use tokio::{
    sync::{mpsc, watch},
    task::AbortHandle,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use super::started_job::StartedJob;
use crate::protocol::{ConversationId, Job, JobId, JobInfo, JobResult, RunScope, ToolOutcome};

/// The jobs of a project with [`JobKind::GoesOn`](crate::protocol::JobKind::GoesOn). The core has one for all its runs. Cheap to share.
///
/// Each belongs to its chat. Its result goes to the run that works there when it ends. When none does, it waits for the next
/// one. Dropping the last of these stops all jobs.
///
/// Known weakness: a result that nobody read yet is gone when the app closes, and so is the job.
#[derive(Clone, Default)]
pub struct LastingJobs(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// The last number of any job, also of those that end with their run. So one number never means two jobs in a chat.
    last_number: AtomicU32,
    state: Mutex<State>,
    works: TaskTracker,
}

#[derive(Default)]
struct State {
    jobs: Vec<Lasting>,
    /// Where the runs that work now read results.
    inboxes: HashMap<ConversationId, mpsc::Sender<JobResult>>,
    unread: Vec<(ConversationId, JobResult)>,
}

struct Lasting {
    job: LastingJob,
    task: AbortHandle,
}

/// One of them, to follow and stop it. Dropping this does nothing to the job.
#[derive(Clone)]
pub struct LastingJob {
    chat: ConversationId,
    started: StartedJob,
    /// `None` until it has ended.
    told: watch::Receiver<Option<Told>>,
}

/// Who got the result of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The run that works in its chat.
    TheRun,
    /// Nobody yet. The next run of its chat reads it.
    Nobody,
}

impl LastingJob {
    /// Which it is.
    pub fn info(&self) -> &JobInfo {
        &self.started.info
    }

    /// The end of what it printed so far.
    pub fn printed(&self) -> String {
        self.started.printed()
    }

    /// Tells it to stop. It has a few seconds to end then.
    pub fn stop(&self) {
        self.started.cancel();
    }

    /// Waits until it has ended, and says how and who knows it. Can be asked again.
    pub async fn ended(&self) -> (ToolOutcome, Told) {
        let gone = ToolOutcome::Stopped { facts: Vec::new() };
        let mut told = self.told.clone();
        let told = match told.wait_for(Option::is_some).await {
            Ok(told) => told.unwrap_or(Told::Nobody),
            Err(_) => Told::Nobody,
        };
        (self.started.ended().await.unwrap_or(gone), told)
    }
}

impl LastingJobs {
    /// A job that did not end yet or whose result can still be read.
    pub fn find(&self, number: JobId) -> Option<LastingJob> {
        let state = self.0.state();
        let mut jobs = state.jobs.iter().map(|lasting| &lasting.job);
        jobs.find(|job| job.info().job == number).cloned()
    }

    /// Whether any of them works now, in any chat.
    pub fn any_works(&self) -> bool {
        let state = self.0.state();
        state.jobs.iter().any(|lasting| lasting.job.works())
    }

    /// Stops those of a chat that is deleted, and forgets their results.
    pub(crate) async fn forget(&self, chat: ConversationId) {
        for job in self.of(chat) {
            job.stop();
            job.ended().await;
        }
        let mut state = self.0.state();
        state.jobs.retain(|lasting| lasting.job.chat != chat);
        state.unread.retain(|(of, _)| *of != chat);
        state.inboxes.remove(&chat);
    }

    /// Cuts all of them off at once and waits until their programs are gone, because the app closes the project. None can be
    /// started afterwards.
    pub async fn end(&self) {
        for lasting in &self.0.state().jobs {
            lasting.task.abort();
        }
        self.0.works.close();
        self.0.works.wait().await;
    }

    /// From now on, a run that works in this chat reads the results. It begins with those that wait.
    pub(crate) fn told_to(&self, chat: ConversationId, inbox: mpsc::Sender<JobResult>) {
        let mut state = self.0.state();
        let (waiting, others) = std::mem::take(&mut state.unread)
            .into_iter()
            .partition(|(of, _)| *of == chat);
        state.unread = others;
        for (chat, result) in waiting {
            // The inbox is empty and has room for many. What does not fit waits for the run after this one.
            if let Err(problem) = inbox.try_send(result) {
                state.unread.push((chat, problem.into_inner()));
            }
        }
        state.inboxes.insert(chat, inbox);
    }

    pub(super) fn next_number(&self) -> JobId {
        JobId(self.0.last_number.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub(super) fn start(
        &self,
        number: JobId,
        job: Job,
        run: &RunScope,
        call: &RunScope,
    ) -> JobInfo {
        let (started, doing) = StartedJob::new(number, job, CancellationToken::new(), run, call);
        let (know, told) = watch::channel(None);
        let (info, chat) = (started.info.clone(), run.conversation);
        let shown = info.clone();
        // It holds nothing of this, so that dropping this still stops it.
        let shared = Arc::downgrade(&self.0);
        let task = self.0.works.spawn(async move {
            let outcome = doing.work().await;
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let to = shared.deliver(chat, JobResult { info, outcome }).await;
            know.send_replace(Some(to));
        });
        self.0.state().jobs.push(Lasting {
            job: LastingJob {
                chat,
                started,
                told,
            },
            task: task.abort_handle(),
        });
        shown
    }

    /// Those of a chat, also those that ended.
    pub(super) fn of(&self, chat: ConversationId) -> Vec<LastingJob> {
        let state = self.0.state();
        let jobs = state.jobs.iter().map(|lasting| &lasting.job);
        jobs.filter(|job| job.chat == chat).cloned().collect()
    }
}

impl LastingJob {
    /// Whether nobody knows its result yet.
    pub(super) fn works(&self) -> bool {
        self.told.borrow().is_none()
    }

    pub(super) fn started(&self) -> &StartedJob {
        &self.started
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where a run of this chat reads. When none works, the result waits for the next one.
    fn inbox_or_keep(
        &self,
        chat: ConversationId,
        result: &JobResult,
    ) -> Option<mpsc::Sender<JobResult>> {
        let mut state = self.state();
        let inbox = state.inboxes.get(&chat);
        let inbox = inbox.filter(|inbox| !inbox.is_closed()).cloned();
        if inbox.is_none() {
            state.unread.push((chat, result.clone()));
        }
        inbox
    }

    async fn deliver(&self, chat: ConversationId, mut result: JobResult) -> Told {
        loop {
            let Some(inbox) = self.inbox_or_keep(chat, &result) else {
                return Told::Nobody;
            };
            match inbox.send(result).await {
                Ok(()) => return Told::TheRun,
                Err(run_is_over) => result = run_is_over.0,
            }
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        for lasting in &self.state().jobs {
            lasting.job.stop();
        }
    }
}
