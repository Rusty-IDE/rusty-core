use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use tokio::time::Instant;

use crate::{
    models::{
        formats::tests::{info, input},
        Patience, Retrying,
    },
    protocol::{
        Clock, Detail, LiveEvent, Model, ModelError, ModelInfo, ModelInput, Reply, ReplyEvent,
        RunScope, StopReason, Usage, WaitingFor,
    },
    test_support::{fake_provider::locked, watched_run_scope, Watch},
};

/// Fails in these ways, then answers.
struct Failing(ModelInfo, Mutex<VecDeque<ModelError>>);

#[async_trait]
impl Model for Failing {
    fn info(&self) -> &ModelInfo {
        &self.0
    }

    async fn reply(&self, _: &ModelInput, _: &RunScope) -> Result<Reply, ModelError> {
        let failure = locked(&self.1).pop_front();
        failure.map_or_else(
            || {
                Ok(Reply {
                    parts: vec![],
                    stop: StopReason::Finished,
                    usage: Usage::default(),
                    keep: None,
                })
            },
            Err,
        )
    }
}

fn retrying(failures: Vec<ModelError>) -> Retrying {
    with_patience(Patience::Short, failures)
}

fn with_patience(patience: Patience, failures: Vec<ModelError>) -> Retrying {
    let failing = Failing(info(), Mutex::new(failures.into()));
    Retrying::new(Arc::new(failing), Watch::database().1, patience)
}

fn temporary() -> ModelError {
    ModelError::Temporary(Detail {
        text: "busy".into(),
    })
}

fn limited(seconds: u64) -> ModelError {
    let retry_after = Some(Duration::from_secs(seconds));
    ModelError::RateLimited { retry_after }
}

/// The result, and the seconds it took.
async fn tried(failures: Vec<ModelError>) -> (Result<Reply, ModelError>, u64) {
    let start = Instant::now();
    let (scope, _live) = watched_run_scope();
    let result = retrying(failures).reply(&input(vec![]), &scope).await;
    (result, start.elapsed().as_secs())
}

#[tokio::test(start_paused = true)]
async fn a_short_problem_is_waited_for() {
    let (result, seconds) = tried(vec![temporary(), temporary()]).await;
    assert_eq!((result.is_ok(), seconds), (true, 2 + 8));
    let (result, seconds) = tried(vec![limited(60)]).await;
    assert_eq!((result.is_ok(), seconds), (true, 60));
    let (result, seconds) = tried(vec![ModelError::RateLimited { retry_after: None }]).await;
    assert_eq!((result.is_ok(), seconds), (true, 2));
}

#[tokio::test(start_paused = true)]
async fn it_gives_up_when_waiting_cannot_help() {
    let (result, seconds) = tried(vec![temporary(), temporary(), temporary()]).await;
    assert_eq!((result, seconds), (Err(temporary()), 10));
    let (result, seconds) = tried(vec![limited(61)]).await;
    let until = |seconds| Some(Watch::database().1.now() + Duration::from_secs(seconds));
    let used_up = |seconds| {
        Err(ModelError::UsedUp {
            until: until(seconds),
        })
    };
    assert_eq!((result, seconds), (used_up(61), 0));
    // A provider that asks for one short wait after the other.
    let (result, seconds) = tried(vec![limited(5), limited(5), limited(5)]).await;
    assert_eq!((result, seconds), (used_up(5), 10));
    let endless = ModelError::UsedUp { until: None };
    let (result, seconds) = tried(vec![limited(u64::MAX)]).await;
    assert_eq!((result, seconds), (Err(endless), 0));
    let (result, seconds) = tried(vec![ModelError::SignInNeeded]).await;
    assert_eq!((result, seconds), (Err(ModelError::SignInNeeded), 0));
}

#[tokio::test(start_paused = true)]
async fn long_work_waits_for_the_network_for_about_a_day() {
    let start = Instant::now();
    let (scope, _live) = watched_run_scope();
    let gone_for_hours = with_patience(Patience::Long, vec![temporary(); 30]);
    let result = gone_for_hours.reply(&input(vec![]), &scope).await;
    let hours = start.elapsed().as_secs() / 3600;
    assert_eq!((result.is_ok(), hours), (true, 2));
    let gone = with_patience(Patience::Long, vec![temporary(); 1_000]);
    let result = gone.reply(&input(vec![]), &scope).await;
    let hours = start.elapsed().as_secs() / 3600 - hours;
    assert_eq!((result, hours), (Err(temporary()), 24));
    let model = with_patience(Patience::Long, vec![limited(3600)]);
    let result = model.reply(&input(vec![]), &scope).await;
    assert!(
        matches!(result, Err(ModelError::UsedUp { .. })),
        "the app waits"
    );
}

#[tokio::test(start_paused = true)]
async fn the_user_sees_the_wait_and_the_new_start() {
    let (scope, mut live) = watched_run_scope();
    let model = retrying(vec![limited(30)]);
    model.reply(&input(vec![]), &scope).await.expect("a reply");
    let until = Watch::database().1.now() + Duration::from_secs(30);
    let waiting = LiveEvent::Waiting(WaitingFor::Provider { until });
    assert_eq!(live.try_recv(), Ok(waiting));
    assert_eq!(live.try_recv(), Ok(LiveEvent::WaitOver));
    let again = live.try_recv();
    assert!(matches!(
        again,
        Ok(LiveEvent::Reply(ReplyEvent::Restarted { .. }))
    ));
}

#[tokio::test(start_paused = true)]
async fn cancelling_ends_the_wait() {
    let (scope, _live) = watched_run_scope();
    let start = Instant::now();
    let cancel = scope.cancel.clone();
    let stop = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        cancel.cancel();
    };
    let model = retrying(vec![limited(30)]);
    let input = input(vec![]);
    let (result, ()) = tokio::join!(model.reply(&input, &scope), stop);
    assert_eq!(result, Err(ModelError::Cancelled));
    assert_eq!(start.elapsed().as_secs(), 1);
}
