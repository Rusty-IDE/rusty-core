//! Closes runs that broke off.

use super::{LeaseError, LeaseStore};
use crate::protocol::{EventStore, RunEvent, RunId, RunOutcome, Sequence};

/// Ends every run whose app stopped in the middle, and returns them.
///
/// For each expired lease it takes the lease again in the name of the same run, saves `RunOutcome::Interrupted` as the
/// last event, and gives the lease back. Taking it fails when the run woke up in the meantime, so a working run is never
/// ended. One that wakes up later cannot save anything more, and stops. When something fails here, the lease still names
/// the run, so the next call tries again.
///
/// A run that already has its last event, or has none at all, only loses its lease.
///
/// Called before a run starts and when a chat is opened to show it. The conversation itself needs nothing: the context marks calls
/// without a result as interrupted when it opens.
///
/// Known weakness: a command the broken-off run started may still work, because nobody was left to stop it.
pub async fn close_broken_runs(
    leases: &dyn LeaseStore,
    events: &dyn EventStore,
) -> Result<Vec<RunId>, LeaseError> {
    let mut closed = Vec::new();
    for lease in leases.expired().await? {
        let lease = match leases.take(lease.conversation, lease.run).await {
            Err(LeaseError::InUse { .. }) => continue,
            taken => taken?,
        };
        let saved = events.read(lease.run, Sequence(0)).await?;
        if saved.last().is_some_and(|last| !last.event.is_last()) {
            let end = RunEvent::Finished(RunOutcome::Interrupted);
            events.append(lease.run, &end).await?;
            closed.push(lease.run);
        }
        leases.release(lease).await?;
    }
    Ok(closed)
}
