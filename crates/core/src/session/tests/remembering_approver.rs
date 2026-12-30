//! How the user's agreement is asked for and remembered.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use uuid::Uuid;

use crate::session::RememberingApprover;
use crate::{
    protocol::{
        Action, Answer, AnsweredBy, Approval, ApprovalAnswer, ApprovalRequest, ApprovalSource,
        Approver, AskUser, ConversationId, EventStore, Grant, Host, Question, Reason, Risk,
        RunEvent, RunId, RunScope, RunSummary, SavedEvent, Sequence, StepEnd, StoreError,
        Timestamp,
    },
    test_support::{command, run_scope},
};

/// A user who always gives the same answer, or nobody.
struct User(Option<ApprovalAnswer>);

#[async_trait]
impl AskUser for User {
    fn can_answer(&self) -> bool {
        self.0.is_some()
    }

    async fn ask(&self, _: Question, _: &RunScope) -> Option<Answer> {
        None
    }
}

#[async_trait]
impl Host for User {
    async fn approve(&self, _: &ApprovalRequest, _: &RunScope) -> ApprovalAnswer {
        tokio::task::yield_now().await;
        self.0.clone().expect("nobody may be asked")
    }
}

/// Keeps the answers that were saved, or fails.
#[derive(Default)]
struct Events {
    saved: Mutex<Vec<(Approval, ApprovalSource)>>,
    broken: bool,
}

#[async_trait]
impl EventStore for Events {
    async fn append(&self, _: RunId, event: &RunEvent) -> Result<SavedEvent, StoreError> {
        if self.broken {
            return Err(StoreError::OutOfDate);
        }
        if let RunEvent::ApprovalAnswered { approval, from, .. } = event {
            let mut saved = self.saved.lock().expect("no test panics here");
            saved.push((approval.clone(), *from));
        }
        Ok(SavedEvent {
            sequence: Sequence(1),
            at: Timestamp::UNIX_EPOCH,
            event: event.clone(),
        })
    }

    async fn read(&self, _: RunId, _: Sequence) -> Result<Vec<SavedEvent>, StoreError> {
        Ok(Vec::new())
    }

    async fn runs(&self) -> Result<Vec<RunSummary>, StoreError> {
        Ok(Vec::new())
    }
}

fn user(approval: Approval, by: AnsweredBy) -> User {
    User(Some(ApprovalAnswer { approval, by }))
}

fn request(program: &str) -> ApprovalRequest {
    ApprovalRequest {
        call: None,
        action: Action::RunCommand(command(program, &[])),
        risk: Risk::Normal,
        grant: Some(Grant::Program(program.into())),
    }
}

/// Asks for each program in turn, and gives back who answered.
async fn sources(user: User, asks: &[(&str, RunScope)]) -> Vec<ApprovalSource> {
    let events = Arc::new(Events::default());
    let approver = RememberingApprover::new(Arc::new(user), events.clone());
    for (program, scope) in asks {
        approver.approve(request(program), scope).await;
    }
    let saved = events.saved.lock().expect("no test panics here");
    saved.iter().map(|(_, from)| *from).collect()
}

fn other_chat() -> RunScope {
    let conversation = ConversationId(Uuid::from_u128(9));
    RunScope {
        conversation,
        ..run_scope()
    }
}

#[tokio::test]
async fn allow_for_session_covers_the_same_grant_in_the_same_chat() {
    use ApprovalSource::{Remembered, User};
    let asks = [
        ("grep", run_scope()),
        ("grep", run_scope()),
        ("ls", run_scope()),
        ("grep", other_chat()),
    ];
    let user = user(Approval::ForSession, AnsweredBy::User);
    assert_eq!(sources(user, &asks).await, [User, Remembered, User, User]);
}

#[tokio::test]
async fn a_second_question_waits_for_the_first_answer() {
    let events = Arc::new(Events::default());
    let user = user(Approval::ForSession, AnsweredBy::User);
    let approver = RememberingApprover::new(Arc::new(user), events.clone());
    let scope = run_scope();
    let ask = || approver.approve(request("grep"), &scope);
    tokio::join!(ask(), ask());
    let saved = events.saved.lock().expect("no test panics here");
    assert_eq!(saved[1].1, ApprovalSource::Remembered);
}

#[tokio::test]
async fn allow_once_is_not_remembered() {
    let asks = [("grep", run_scope()), ("grep", run_scope())];
    let user = user(Approval::Once, AnsweredBy::User);
    assert_eq!(sources(user, &asks).await, [ApprovalSource::User; 2]);
}

#[tokio::test]
async fn an_answer_of_auto_mode_is_saved_as_such() {
    let user = user(Approval::Once, AnsweredBy::AutoMode);
    let sources = sources(user, &[("grep", run_scope())]).await;
    assert_eq!(sources, [ApprovalSource::AutoMode]);
}

#[tokio::test]
async fn auto_mode_cannot_agree_to_what_is_for_the_user_alone() {
    let step = ApprovalRequest {
        action: Action::EndStep {
            workflow: "Release".into(),
            step: "Tag".into(),
            end: StepEnd::NotProven,
            report: "It is tagged.".into(),
        },
        grant: None,
        ..request("")
    };
    for (by, may) in [(AnsweredBy::AutoMode, false), (AnsweredBy::User, true)] {
        let approver = RememberingApprover::new(
            Arc::new(user(Approval::Once, by)),
            Arc::new(Events::default()),
        );
        let approval = approver.approve(step.clone(), &run_scope()).await;
        assert_eq!(approval == Approval::Once, may, "{approval:?}");
    }
}

#[tokio::test]
async fn it_is_refused_when_nobody_can_answer() {
    let events = Arc::new(Events::default());
    let approver = RememberingApprover::new(Arc::new(User(None)), events.clone());
    let approval = approver.approve(request("grep"), &run_scope()).await;
    let expected = Approval::Refused(Some(Reason::new("nobody is there to allow it")));
    assert_eq!(approval, expected);
    let saved = events.saved.lock().expect("no test panics here").clone();
    assert_eq!(saved, [(expected, ApprovalSource::Nobody)]);
}

#[tokio::test]
async fn an_answer_that_cannot_be_saved_allows_nothing() {
    let events = Arc::new(Events {
        broken: true,
        ..Events::default()
    });
    let user = user(Approval::ForSession, AnsweredBy::User);
    let approver = RememberingApprover::new(Arc::new(user), events);
    for _ in 0..2 {
        let approval = approver.approve(request("grep"), &run_scope()).await;
        assert!(
            matches!(approval, Approval::Refused(Some(_))),
            "{approval:?}"
        );
    }
}

#[tokio::test]
async fn what_offers_no_grant_is_asked_again() {
    let events = Arc::new(Events::default());
    let user = user(Approval::ForSession, AnsweredBy::User);
    let approver = RememberingApprover::new(Arc::new(user), events.clone());
    for _ in 0..2 {
        let request = ApprovalRequest {
            grant: None,
            ..request("grep")
        };
        approver.approve(request, &run_scope()).await;
    }
    let saved = events.saved.lock().expect("no test panics here");
    assert!(saved.iter().all(|(_, from)| *from == ApprovalSource::User));
}
