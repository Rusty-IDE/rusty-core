//! The core, ready to use.

use std::{cmp::Reverse, sync::Arc};

use super::{
    parts::CoreParts,
    settle::{go_back, keep_changes, open_changes, settle_part, undo_changes},
    start_run::start_run,
    RunHandle, SettleError, StartError,
};
use crate::{
    context::conversation::{AppSettings, ChatPin, ChatSummary, Pin},
    models::{Freshness, Integration, ModelList, Quota},
    protocol::{
        ConversationId, CredentialName, EntryNumber, IntegrationName, ModelError, PointId, RunId,
        RunSummary, SavedEntry, SavedEvent, Sequence, SkillName, StoreError, WorkNotes,
    },
    recipe::Recipe,
    session::{close_broken_runs, DeleteError},
    skills::FoundSkills,
    tools::{Changes, Decisions, LastingJobs, Part, PartChoice},
    workflows::FoundWorkflows,
};

/// Starts runs. Belongs to one project, and can serve many of its conversations at once. Cheap to share.
#[derive(Clone)]
pub struct Core {
    parts: Arc<CoreParts>,
}

impl Core {
    pub(super) fn new(parts: CoreParts) -> Self {
        let parts = Arc::new(parts);
        Self { parts }
    }

    pub(super) fn parts(&self) -> &CoreParts {
        &self.parts
    }

    /// Adds the models of a provider, or replaces the one with this name, such as when the user changed the address of a server.
    /// A run that works now keeps the model it has.
    pub fn connect(&self, integration: Arc<dyn Integration>) {
        self.parts.connect(integration);
    }

    /// Has a request checked and starts it.
    ///
    /// The first saved event holds the pass, with its warnings for the user. Returns when the pass is saved and the
    /// loop has started, not when the work is done.
    pub async fn start(&self, recipe: Recipe) -> Result<RunHandle, StartError> {
        start_run(recipe, &self.parts).await
    }

    /// The run that works in a conversation, to follow and steer it again after losing its handle. The updates begin
    /// after `after`, so nothing is missed or shown twice. `None` when no run of this app works there.
    pub async fn active_run(
        &self,
        conversation: ConversationId,
        after: Sequence,
    ) -> Result<Option<RunHandle>, StoreError> {
        let Some(controls) = self.parts.active.find(conversation) else {
            return Ok(None);
        };
        let events = self.parts.stores.events.clone();
        RunHandle::follow(controls, events, after).await.map(Some)
    }

    /// The background jobs that go on after the run that started them. `RunEvent::JobStarted` tells of each. End them before
    /// the app closes the project.
    pub fn lasting_jobs(&self) -> &LastingJobs {
        &self.parts.lasting_jobs
    }

    /// The models an account can use, for the app's model list.
    pub async fn models(
        &self,
        integration: &IntegrationName,
        credential: &CredentialName,
        freshness: Freshness,
    ) -> Result<ModelList, ModelError> {
        let integration = self.parts.integration(integration)?;
        let list = self
            .parts
            .catalog
            .list(integration.as_ref(), credential, freshness);
        list.await
    }

    /// How much of a subscription is used. `None` when the provider does not tell, so the app shows nothing.
    pub async fn quota(
        &self,
        integration: &IntegrationName,
        credential: &CredentialName,
    ) -> Result<Option<Quota>, ModelError> {
        match self.parts.integration(integration)?.quota() {
            Some(source) => source.quota(credential).await.map(Some),
            None => Ok(None),
        }
    }

    /// The skills of the project for the app's list, and what is wrong with those that cannot be used.
    pub async fn skills(&self) -> FoundSkills {
        self.parts.skills().await
    }

    /// The workflows of the project for the app's list, and what is wrong with those that cannot be started.
    pub async fn workflows(&self) -> FoundWorkflows {
        self.parts.workflows().await
    }

    /// The user's chats, old ones included, the one used last first.
    pub async fn chats(&self) -> Result<Vec<ChatSummary>, StoreError> {
        let mut chats = self.parts.stores.conversations.list().await?;
        if let Some(old_chats) = &self.parts.old_chats {
            let mut old = old_chats.list().await?;
            old.retain(|old| {
                let mut new = chats.iter();
                new.all(|new| new.conversation != old.conversation)
            });
            chats.extend(old);
        }
        chats.sort_by_key(|chat| (Reverse(chat.pinned), Reverse(chat.last_used)));
        Ok(chats)
    }

    /// One chat, to show it. An old chat is converted here, the first time it is opened. An unknown one is empty.
    ///
    /// Runs that broke off with an earlier app get their ending first, so that none looks as if it still worked.
    pub async fn chat(&self, conversation: ConversationId) -> Result<OpenChat, StoreError> {
        let (leases, events) = (&self.parts.stores.leases, &self.parts.events);
        // The chat can be shown without it, and it is done again before a run starts.
        drop(close_broken_runs(leases.as_ref(), events.as_ref()).await);
        let chat = self.parts.chat(conversation).await?;
        Ok(OpenChat {
            notes: chat.work_notes(),
            open_skill: chat.skills().open,
            entries: chat.entries,
            pinned: chat.pinned,
            app_settings: chat.app_settings,
        })
    }

    /// Pins or unpins a chat in the list, importing an older chat if needed.
    pub async fn set_chat_pinned(
        &self,
        conversation: ConversationId,
        pin: ChatPin,
    ) -> Result<(), StoreError> {
        self.parts.chat(conversation).await?;
        self.parts
            .stores
            .conversations
            .set_chat_pinned(conversation, pin)
            .await
    }

    /// Pins an entry, so that it is never shortened away, or removes the pin. Allowed while a run works.
    pub async fn pin(
        &self,
        conversation: ConversationId,
        entry: EntryNumber,
        pin: Pin,
    ) -> Result<(), StoreError> {
        let chats = &self.parts.stores.conversations;
        chats.set_pin(conversation, entry, pin).await
    }

    /// Saves the app's settings of a chat. Allowed while a run works.
    pub async fn save_app_settings(
        &self,
        conversation: ConversationId,
        settings: AppSettings,
    ) -> Result<(), StoreError> {
        let chats = &self.parts.stores.conversations;
        chats.set_app_settings(conversation, settings).await
    }

    /// Deletes a chat and everything saved about it, its old file included, for good. The app must have asked the
    /// user. The files of the project stay as they are.
    ///
    /// The database comes first, because it refuses while a run uses the chat. When the old file then cannot be
    /// deleted, that is an error, and the chat is listed from the file again, so the user sees it and can retry.
    pub async fn delete_chat(&self, conversation: ConversationId) -> Result<(), DeleteError> {
        self.parts.stores.remover.delete(conversation).await?;
        self.parts.lasting_jobs.forget(conversation).await;
        if let Some(old_chats) = &self.parts.old_chats {
            old_chats.delete(conversation).await?;
        }
        let kept = self.parts.workspace.changes(conversation).forget();
        Ok(kept.map_err(|problem| StoreError::Unavailable(problem.to_string()))?)
    }

    /// Work of a chat that the user can still keep or undo: of every run since the user decided last, or of virtual mode. `None` when
    /// there is none. `Changes::run_finished` says whether it is done. The next message goes on with it, so the app may show this and need not ask.
    ///
    /// Fails with `InUse` while a run works in the chat. For a moment no run can start there.
    pub async fn open_changes(
        &self,
        conversation: ConversationId,
    ) -> Result<Option<Changes>, SettleError> {
        open_changes(conversation, &self.parts).await
    }

    /// Keeps the open changes of a chat. Those of virtual mode are written into the project, all or none. They cannot be
    /// undone after this.
    ///
    /// Files marked `Leave` in `decisions` are not written, and the model is told.
    pub async fn keep_changes(
        &self,
        conversation: ConversationId,
        decisions: &Decisions,
    ) -> Result<(), SettleError> {
        keep_changes(conversation, decisions, &self.parts).await
    }

    /// Undoes the open work of a chat: every file is as before, and the model reads only a short note about the work. The
    /// user can still read all of it. The app must have asked the user.
    ///
    /// Files marked `Leave` in `decisions` keep their changes, and the model is told.
    pub async fn undo_changes(
        &self,
        conversation: ConversationId,
        decisions: &Decisions,
    ) -> Result<(), SettleError> {
        undo_changes(conversation, decisions, &self.parts).await
    }

    /// Keeps or undoes a part of what was changed in one file, such as single lines. The rest stays open. Undoing tells the model, which
    /// still knows the chat. Changes of virtual mode have no parts.
    ///
    /// Fails with `NotDecided` when the file is not as the user saw it.
    pub async fn settle_part(
        &self,
        conversation: ConversationId,
        choice: PartChoice,
        part: Part,
    ) -> Result<(), SettleError> {
        settle_part(conversation, choice, part, &self.parts).await
    }

    /// Goes back to the end of a milestone of a plan, see [`DoneStep::point`](crate::protocol::DoneStep). The files are as they were
    /// then, and the next message goes on with the milestone after it. The app must have asked the user.
    ///
    /// Fails with `NothingOpen` when nothing happened since, or when the changes were kept and the point is gone.
    pub async fn go_back(
        &self,
        conversation: ConversationId,
        point: PointId,
        decisions: &Decisions,
    ) -> Result<(), SettleError> {
        go_back(conversation, point, decisions, &self.parts).await
    }

    /// The saved events of a run after `after`, also when the run is over.
    pub async fn events(&self, run: RunId, after: Sequence) -> Result<Vec<SavedEvent>, StoreError> {
        self.parts.stores.events.read(run, after).await
    }

    /// Every run of the project, those of sub-agents included, the last one first.
    pub async fn runs(&self) -> Result<Vec<RunSummary>, StoreError> {
        self.parts.stores.events.runs().await
    }
}

/// A chat, ready to show.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenChat {
    /// Every entry, also those the model now reads only as a summary.
    pub entries: Vec<SavedEntry>,
    /// The entries the user pinned.
    pub pinned: Vec<EntryNumber>,
    /// The task list, the workflow, and what was explored.
    pub notes: WorkNotes,
    /// The skill that is open.
    pub open_skill: SkillName,
    /// The app's settings, if it saved any.
    pub app_settings: Option<AppSettings>,
}
