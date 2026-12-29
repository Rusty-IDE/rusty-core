//! How a run keeps its lease. Time is simulated.

use std::{sync::Arc, time::Duration};

use tokio::time::sleep;
use uuid::Uuid;

use crate::{
    protocol::RunId,
    session::{KeptLease, LeaseError, LeaseStore, LEASE_TIME, RENEW_EVERY},
    test_support::{run_scope, Watch},
};

/// A little more than the time between two renewals.
const A_TURN: Duration = Duration::from_secs(RENEW_EVERY.as_secs() + 1);
const OTHER: RunId = RunId(Uuid::from_u128(99));

#[tokio::test(start_paused = true)]
async fn it_is_renewed_until_it_is_given_back() {
    let (database, watch) = Watch::database();
    let scope = run_scope();
    let lease = KeptLease::take(Arc::new(database.clone()), &scope).await;
    let lease = lease.expect("it is free");
    for _ in 0..10 {
        watch.pass(A_TURN);
        sleep(A_TURN).await;
    }
    let taken = database.take(scope.conversation, OTHER).await;
    assert_eq!(taken, Err(LeaseError::InUse { by: scope.run }));
    lease.release().await;
    let taken = database.take(scope.conversation, OTHER).await;
    taken.expect("it is free");
    assert!(!scope.cancel.is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn a_run_that_lost_its_lease_stops() {
    let (database, watch) = Watch::database();
    let scope = run_scope();
    let _lease = KeptLease::take(Arc::new(database.clone()), &scope).await;
    watch.pass(LEASE_TIME);
    let taken = database.take(scope.conversation, OTHER).await;
    taken.expect("the old one ended");
    sleep(A_TURN).await;
    // The store answers from another thread.
    let stopped = tokio::time::timeout(A_TURN, scope.cancel.cancelled()).await;
    stopped.expect("the run is told");
}
