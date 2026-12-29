//! Keeps the lease of a run for as long as the run works.

use std::sync::Arc;

use tokio::{task::JoinSet, time::sleep};

use super::{Lease, LeaseError, LeaseStore, RENEW_EVERY};
use crate::protocol::RunScope;

/// A lease that is renewed until it is given back.
///
/// Dropping this without `release` only stops the renewing. The lease then ends by itself, and the run is closed as
/// interrupted.
pub struct KeptLease {
    leases: Arc<dyn LeaseStore>,
    lease: Lease,
    /// Holds the one task that renews. Dropping it stops the task.
    renewing: JoinSet<()>,
}

impl KeptLease {
    /// Takes the conversation for a run, and stops the run should the lease be lost.
    pub async fn take(leases: Arc<dyn LeaseStore>, scope: &RunScope) -> Result<Self, LeaseError> {
        let lease = leases.take(scope.conversation, scope.run).await?;
        let mut renewing = JoinSet::new();
        renewing.spawn(renew(leases.clone(), lease.clone(), scope.clone()));
        Ok(Self {
            leases,
            lease,
            renewing,
        })
    }

    /// Gives the conversation back. When that fails, the lease ends by itself.
    pub async fn release(mut self) {
        // A renewal in between would find the lease gone and take it for lost.
        self.renewing.shutdown().await;
        drop(self.leases.release(self.lease.clone()).await);
    }
}

async fn renew(leases: Arc<dyn LeaseStore>, lease: Lease, scope: RunScope) {
    loop {
        sleep(RENEW_EVERY).await;
        match leases.renew(&lease).await {
            // The store may work again the next time.
            Ok(_) | Err(LeaseError::Store(_)) => {}
            Err(LeaseError::Lost | LeaseError::InUse { .. }) => {
                scope.cancel.cancel();
                return;
            }
        }
    }
}
