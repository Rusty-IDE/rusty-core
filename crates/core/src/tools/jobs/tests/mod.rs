//! How background jobs run and end. Time is simulated where a test would wait.

use std::time::Duration;

use async_trait::async_trait;
use tokio::{sync::mpsc, time::sleep};

use crate::{
    protocol::{
        Access, CallId, Fact, Job, JobId, JobKind, JobResult, JobStatus, JobWork, Jobs, LiveEvent,
        RunScope, ToolOutcome, ToolProblem, UnknownJob,
    },
    test_support::{run_scope, watched_run_scope},
    tools::BackgroundJobs,
};

/// What a job of a test does.
enum Work {
    /// Prints this many pieces of a hundred bytes, one each millisecond, and ends.
    Print(usize),
    /// Works until it is told to stop, and reports a fact then.
    UntilStopped,
    /// Never stops.
    Stubborn,
    Crash,
    /// Answers which call it belongs to and what it has to do without.
    TellScope,
}

#[async_trait]
impl JobWork for Work {
    async fn run(self: Box<Self>, scope: &RunScope) -> ToolOutcome {
        match *self {
            Work::Print(pieces) => {
                for piece in 0..pieces {
                    let text = format!("{piece:0>99}\n");
                    let call = CallId("call-1".into());
                    scope.live.send(LiveEvent::ToolOutput { call, text });
                    sleep(Duration::from_millis(1)).await;
                }
                sleep(Duration::from_secs(60)).await;
                done("printed")
            }
            Work::UntilStopped => {
                scope.cancel.cancelled().await;
                ToolOutcome::Stopped { facts: stopped() }
            }
            Work::Stubborn => std::future::pending().await,
            Work::Crash => panic!("a crash, as this test wants"),
            Work::TellScope => done(&format!("{:?} {:?}", scope.call, scope.without)),
        }
    }
}

fn stopped() -> Vec<Fact> {
    vec![Fact::Searched { text: "end".into() }]
}

fn done(text: &str) -> ToolOutcome {
    ToolOutcome::Done {
        text: text.into(),
        facts: Vec::new(),
    }
}

fn job(work: Work) -> Job {
    Job {
        label: "work".into(),
        kind: JobKind::Ends,
        work: Box::new(work),
        input: None,
    }
}

fn jobs_of(run: &RunScope) -> (BackgroundJobs, mpsc::Receiver<JobResult>) {
    let (sender, ended) = mpsc::channel(10);
    (
        BackgroundJobs::new(run.clone(), sender, Default::default()),
        ended,
    )
}

#[tokio::test(start_paused = true)]
async fn a_result_arrives_once_and_can_be_read_again() {
    let run = run_scope();
    let (jobs, mut ended) = jobs_of(&run);
    let first = jobs.start(job(Work::Print(1)), &run).job;
    let second = jobs.start(job(Work::UntilStopped), &run).job;
    assert_eq!((first, second), (JobId(1), JobId(2)));
    let running = |jobs: &BackgroundJobs| -> Vec<u32> {
        jobs.running().iter().map(|info| info.job.0).collect()
    };
    assert_eq!(running(&jobs), [1, 2]);

    let result = ended.recv().await.expect("it ends");
    assert_eq!((result.info.job, result.outcome), (first, done("printed")));
    assert_eq!(running(&jobs), [2]);
    let finished = Ok(JobStatus::Finished(done("printed")));
    assert_eq!(jobs.status(first).await, finished);
    assert_eq!(jobs.stop(first).await, Ok(()));
    assert_eq!(jobs.status(first).await, finished);
    assert!(ended.try_recv().is_err());

    let missing = Err(UnknownJob(JobId(3)));
    assert_eq!(jobs.status(JobId(3)).await.map(|_| ()), missing);
    assert_eq!(jobs.stop(JobId(3)).await, missing);
}

#[tokio::test(start_paused = true)]
async fn a_job_outlives_its_call_but_not_its_run() {
    let run = run_scope();
    let (jobs, mut ended) = jobs_of(&run);
    let call = run.for_call(CallId("call-1".into()), vec![Access::RunCommands]);
    jobs.start(job(Work::TellScope), &call);
    let expected = done("Some(CallId(\"call-1\")) [RunCommands]");
    assert_eq!(ended.recv().await.expect("it ends").outcome, expected);

    jobs.start(job(Work::UntilStopped), &call);
    call.cancel.cancel();
    sleep(Duration::from_secs(5)).await;
    assert_eq!(jobs.running().len(), 1);
    run.cancel.cancel();
    let outcome = ended.recv().await.expect("it ends").outcome;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: stopped() });
}

#[tokio::test(start_paused = true)]
async fn stopping_waits_until_the_job_has_ended() {
    let run = run_scope();
    let (jobs, _ended) = jobs_of(&run);
    let polite = jobs.start(job(Work::UntilStopped), &run).job;
    let stubborn = jobs.start(job(Work::Stubborn), &run).job;
    for number in [polite, stubborn] {
        assert_eq!(jobs.stop(number).await, Ok(()));
    }
    assert_eq!(jobs.running(), []);
    let status = jobs.status(stubborn).await;
    assert!(
        matches!(
            &status,
            Ok(JobStatus::Finished(ToolOutcome::Failed {
                problem: ToolProblem::Interrupted,
                ..
            }))
        ),
        "{status:?}"
    );
}

#[tokio::test]
async fn a_crash_fails_only_its_job() {
    let run = run_scope();
    let (jobs, mut ended) = jobs_of(&run);
    jobs.start(job(Work::Crash), &run);
    let outcome = ended.recv().await.expect("it ends").outcome;
    assert!(
        matches!(
            &outcome,
            ToolOutcome::Failed {
                problem: ToolProblem::Internal,
                ..
            }
        ),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn nothing_goes_on_without_the_run() {
    let run = run_scope();
    let (jobs, mut ended) = jobs_of(&run);
    jobs.start(job(Work::UntilStopped), &run);
    drop(jobs);
    let outcome = ended.recv().await.expect("it ends").outcome;
    assert_eq!(outcome, ToolOutcome::Stopped { facts: stopped() });
}

#[tokio::test(start_paused = true)]
async fn the_end_of_what_a_job_printed_can_be_read() {
    let (run, mut seen) = watched_run_scope();
    let (jobs, _ended) = jobs_of(&run);
    let number = jobs.start(job(Work::Print(500)), &run).job;
    sleep(Duration::from_secs(1)).await;
    let Ok(JobStatus::Running { output, printed }) = jobs.status(number).await else {
        panic!("it still works")
    };
    assert!(output.ends_with("0499\n"), "{output}");
    assert_eq!(printed, 50_000);
    assert!(
        (16_000..=32_000).contains(&output.len()),
        "{}",
        output.len()
    );
    let event = seen.try_recv();
    assert!(
        matches!(&event, Ok(LiveEvent::ToolOutput { text, .. }) if text.ends_with("000\n")),
        "the run shows it too: {event:?}"
    );
}
