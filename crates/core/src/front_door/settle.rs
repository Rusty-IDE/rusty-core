//! The user's choice about work that is still open: look at it, keep it, or undo it.
//!
//! Work is open after every run that changed something, and after one that did not finish. It stays open until the user decides,
//! however many messages follow: the user may ask about it first, or want something else. The next message goes on with it. Each function here holds the lease of the chat, so no run can work in it meanwhile.
//!
//! Undoing goes in this order: put the files back, add the note to the chat, forget the originals. After a crash in between,
//! the user is asked again, and doing it twice changes nothing.

use super::{
    connections::Connections,
    parts::CoreParts,
    settle_notes::{all_undone, in_words, not_kept, part_undone},
};
use crate::{
    context::conversation::{after_point, undone},
    protocol::{
        ConversationId, Entry, EntryNumber, PointId, Reason, RunEvent, RunId, RunOutcome,
        SavedEntry, Sequence, StoreError, WorkspacePath,
    },
    session::{close_broken_runs, KeptLease, LeaseError},
    tools::{Changes, ChatChanges, ChoiceError, Decisions, FileError, Part, PartChoice},
};

/// What is open in a chat. `None` when nothing is. It can be open without a changed file, after a run that only failed.
pub(super) async fn open_changes(
    chat: ConversationId,
    core: &CoreParts,
) -> Result<Option<Changes>, SettleError> {
    let held = HeldChat::take(chat, core).await?;
    let found = held.look().await;
    held.lease.release().await;
    found
}

/// Keeps the changes of a chat. Those of virtual mode are written into the project now.
pub(super) async fn keep_changes(
    chat: ConversationId,
    decisions: &Decisions,
    core: &CoreParts,
) -> Result<(), SettleError> {
    let held = HeldChat::take(chat, core).await?;
    let done = held.keep(decisions).await;
    held.lease.release().await;
    done
}

/// Puts the files back, and hides the work from the model. Refused while any run or job works in the project, because it could
/// take the files for changes of its own.
pub(super) async fn undo_changes(
    chat: ConversationId,
    decisions: &Decisions,
    core: &CoreParts,
) -> Result<(), SettleError> {
    nothing_works(core)?;
    let held = HeldChat::take(chat, core).await?;
    let done = held.undo(decisions).await;
    held.lease.release().await;
    done
}

/// Puts the files back as they were at the end of a milestone, and hides the work since then from the model. What was done
/// before stays open, and the next message goes on with the milestone after it. Refused like [`undo_changes`].
pub(super) async fn go_back(
    chat: ConversationId,
    point: PointId,
    decisions: &Decisions,
    core: &CoreParts,
) -> Result<(), SettleError> {
    nothing_works(core)?;
    let held = HeldChat::take(chat, core).await?;
    let done = held.go_back(point, decisions).await;
    held.lease.release().await;
    done
}

/// Keeps or undoes a part of one file. The rest stays open, and the chat still counts. Undoing is refused like [`undo_changes`].
pub(super) async fn settle_part(
    chat: ConversationId,
    choice: PartChoice,
    part: Part,
    core: &CoreParts,
) -> Result<(), SettleError> {
    if choice == PartChoice::Undo {
        nothing_works(core)?;
    }
    let held = HeldChat::take(chat, core).await?;
    let done = held.settle_part(choice, part).await;
    held.lease.release().await;
    done
}

fn nothing_works(core: &CoreParts) -> Result<(), SettleError> {
    if let Some(by) = core.active.any() {
        return Err(SettleError::InUse { by });
    }
    if core.lasting_jobs.any_works() {
        return Err(SettleError::JobWorks);
    }
    Ok(())
}

/// A chat that no run can use now.
struct HeldChat<'a> {
    chat: ConversationId,
    /// Stands for the choice in the lease and in the entry it adds. It has no events, because no run works.
    run: RunId,
    lease: KeptLease,
    changes: ChatChanges,
    core: &'a CoreParts,
}

impl<'a> HeldChat<'a> {
    async fn take(chat: ConversationId, core: &'a CoreParts) -> Result<Self, SettleError> {
        let leases = &core.stores.leases;
        close_broken_runs(leases.as_ref(), core.events.as_ref()).await?;
        let scope = Connections::new(chat, core.clock.clone(), core.lasting_jobs.clone()).scope;
        Ok(Self {
            chat,
            run: scope.run,
            lease: KeptLease::take(leases.clone(), &scope).await?,
            changes: core.workspace.changes(chat),
            core,
        })
    }

    async fn look(&self) -> Result<Option<Changes>, SettleError> {
        match self.changes.first()? {
            Some(_) => Ok(Some(self.changes.all().await?)),
            None => Ok(None),
        }
    }

    async fn keep(&self, decisions: &Decisions) -> Result<(), SettleError> {
        self.changes.first()?.ok_or(SettleError::NothingOpen)?;
        let settled = self.changes.keep(decisions).await?;
        if !settled.left.is_empty() {
            let entries = self.entries().await?;
            self.record(&entries, not_kept(&settled.left)).await?;
        }
        Ok(self.changes.forget()?)
    }

    async fn undo(&self, decisions: &Decisions) -> Result<(), SettleError> {
        let first = self.changes.first()?.ok_or(SettleError::NothingOpen)?;
        let attempt = self.changes.attempt()?;
        let (was_reviewed, mut left) = (attempt.was_reviewed(), attempt.kept_before());
        let settled = self.changes.undo(decisions).await?;
        left.retain(|path| !settled.left.contains(path));
        left.extend(settled.left);
        let entries = self.entries().await?;
        if was_reviewed {
            // What was said about the work is still true, such as what the user wants instead.
            self.record(&entries, all_undone(&left)).await?;
            return Ok(self.changes.forget()?);
        }
        // A run that failed before its message was recorded leaves nothing to hide.
        if let Some(last) = entries.last().filter(|last| last.number >= first) {
            let why = self.how_it_ended(last).await?;
            let note = undone(&entries, first, why, left);
            self.record(&entries, note).await?;
        }
        Ok(self.changes.forget()?)
    }

    async fn go_back(&self, point: PointId, decisions: &Decisions) -> Result<(), SettleError> {
        let entries = self.entries().await?;
        let first = after_point(&entries, point).ok_or(SettleError::NothingOpen)?;
        let settled = self.changes.go_back(point, decisions).await?;
        let settled = settled.ok_or(SettleError::NothingOpen)?;
        let why = Reason::new("the user went back to the end of an earlier milestone");
        let note = undone(&entries, first, why, settled.left);
        Ok(self.record(&entries, note).await?)
    }

    async fn settle_part(&self, choice: PartChoice, part: Part) -> Result<(), SettleError> {
        self.changes.first()?.ok_or(SettleError::NothingOpen)?;
        let path = part.path.clone();
        self.changes.settle_part(choice, part).await?;
        if choice == PartChoice::Undo {
            let entries = self.entries().await?;
            self.record(&entries, part_undone(&path)).await?;
        }
        if self.changes.all().await?.files.is_empty() {
            self.changes.forget()?;
        }
        Ok(())
    }

    async fn entries(&self) -> Result<Vec<SavedEntry>, StoreError> {
        let chat = self.core.stores.conversations.load(self.chat).await?;
        Ok(chat.entries)
    }

    async fn record(&self, entries: &[SavedEntry], entry: Entry) -> Result<(), StoreError> {
        let last: Option<EntryNumber> = entries.last().map(|last| last.number);
        let chats = &self.core.stores.conversations;
        let added = chats.add(self.chat, last, self.run, vec![entry]).await;
        added.map(drop)
    }

    /// How the run ended that added this entry.
    async fn how_it_ended(&self, last: &SavedEntry) -> Result<Reason, StoreError> {
        let mut events = Vec::new();
        if let Some(run) = last.run {
            events = self.core.events.read(run, Sequence(0)).await?;
        }
        Ok(match events.pop().map(|last| last.event) {
            Some(RunEvent::Finished(outcome)) => in_words(outcome),
            _ => in_words(RunOutcome::Interrupted),
        })
    }
}

/// The choice was not carried out. No file was changed, unless the reason says so.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettleError {
    /// A run works. Wait for its end, or stop it.
    #[error("a run still works")]
    InUse {
        /// That run.
        by: RunId,
    },
    /// A job in the background goes on after its run, and may change files. Wait for its end, or stop it.
    #[error("a job still works in the background")]
    JobWorks,
    /// Everything is kept or undone already.
    #[error("nothing is open in this chat")]
    NothingOpen,
    /// Someone else changed these files too. Ask the user about each, and try again with the answers.
    #[error("someone else changed some of the files too: {0:?}")]
    NotDecided(Vec<WorkspacePath>),
    /// Something did not work.
    #[error("the changes cannot be used: {}", .0.0)]
    Unavailable(Reason),
}

impl From<ChoiceError> for SettleError {
    fn from(problem: ChoiceError) -> Self {
        match problem {
            ChoiceError::NotDecided(files) => Self::NotDecided(files),
            ChoiceError::Failed(_) | ChoiceError::Unavailable(_) => {
                Self::Unavailable(Reason::new(problem.to_string()))
            }
        }
    }
}

impl From<LeaseError> for SettleError {
    fn from(problem: LeaseError) -> Self {
        match problem {
            LeaseError::InUse { by } => Self::InUse { by },
            LeaseError::Lost | LeaseError::Store(_) => {
                Self::Unavailable(Reason::new(problem.to_string()))
            }
        }
    }
}

impl From<StoreError> for SettleError {
    fn from(problem: StoreError) -> Self {
        Self::Unavailable(Reason::new(problem.to_string()))
    }
}

impl From<FileError> for SettleError {
    fn from(problem: FileError) -> Self {
        Self::Unavailable(Reason::new(problem.to_string()))
    }
}
