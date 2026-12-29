//! Asks the user once, and remembers what was allowed for the session.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use async_trait::async_trait;

use crate::protocol::{
    AnsweredBy, Approval, ApprovalRequest, ApprovalSource, Approver, ConversationId, EventStore,
    Grant, Host, Reason, RunEvent, RunScope,
};

/// What one chat allowed. Whoever holds the lock may ask, so a chat has one open question at a time.
type Allowed = Arc<tokio::sync::Mutex<HashSet<Grant>>>;

/// The real [`Approver`]. One serves every run, so a grant lasts for the whole chat and not only one message.
pub struct RememberingApprover {
    host: Arc<dyn Host>,
    events: Arc<dyn EventStore>,
    chats: Mutex<HashMap<ConversationId, Allowed>>,
}

impl RememberingApprover {
    /// Starts with nothing allowed.
    pub fn new(host: Arc<dyn Host>, events: Arc<dyn EventStore>) -> Self {
        Self {
            host,
            events,
            chats: Mutex::default(),
        }
    }

    fn allowed_in(&self, chat: ConversationId) -> Allowed {
        let mut chats = self.chats.lock().unwrap_or_else(PoisonError::into_inner);
        chats.entry(chat).or_default().clone()
    }

    async fn ask(&self, request: &ApprovalRequest, scope: &RunScope) -> (Approval, ApprovalSource) {
        if !self.host.can_answer() {
            let why = Reason::new("nobody is there to allow it");
            return (Approval::Refused(Some(why)), ApprovalSource::Nobody);
        }
        let answer = self.host.approve(request, scope).await;
        if answer.by == AnsweredBy::AutoMode && request.action.is_for_the_user_alone() {
            let why = Reason::new("only the user can agree to this, and Auto mode answered");
            return (Approval::Refused(Some(why)), ApprovalSource::AutoMode);
        }
        let from = match answer.by {
            AnsweredBy::User => ApprovalSource::User,
            AnsweredBy::AutoMode => ApprovalSource::AutoMode,
        };
        (answer.approval, from)
    }
}

#[async_trait]
impl Approver for RememberingApprover {
    async fn approve(&self, request: ApprovalRequest, scope: &RunScope) -> Approval {
        let allowed = self.allowed_in(scope.conversation);
        let mut allowed = allowed.lock().await;
        let (approval, from) = if request
            .grant
            .as_ref()
            .is_some_and(|grant| allowed.contains(grant))
        {
            (Approval::Once, ApprovalSource::Remembered)
        } else {
            self.ask(&request, scope).await
        };
        let grant = request.grant.clone();
        let answered = RunEvent::ApprovalAnswered {
            request,
            approval: approval.clone(),
            from,
        };
        if self.events.append(scope.run, &answered).await.is_err() {
            return Approval::Refused(Some(Reason::new("the answer could not be saved")));
        }
        if approval == Approval::ForSession {
            allowed.extend(grant);
        }
        approval
    }
}
