//! The clock of a run.

use std::{sync::Arc, time::Duration};

use super::support::{bench_with, request, run_program, Turn, User};
use crate::{
    front_door::run_clock::{RunClock, UnhurriedApprover},
    protocol::{
        Approval, ApprovalRequest, Approver, Clock, Limits, RunEvent, RunOutcome, RunScope,
        Timestamp,
    },
    test_support::{command, run_scope, Watch},
};

const MINUTE: Duration = Duration::from_secs(60);

/// Lets time pass while it is asked, and asks itself again if there is a second question.
struct Slow(Arc<Watch>);

#[async_trait::async_trait]
impl Approver for Slow {
    async fn approve(&self, _: ApprovalRequest, _: &RunScope) -> Approval {
        self.0.pass(MINUTE);
        tokio::task::yield_now().await;
        Approval::Once
    }
}

fn question() -> ApprovalRequest {
    ApprovalRequest {
        call: None,
        action: crate::protocol::Action::RunCommand(command("ls", &[])),
        risk: crate::protocol::Risk::Normal,
        grant: None,
    }
}

#[tokio::test]
async fn it_stands_still_while_the_user_is_asked_also_twice_at_once() {
    let (_, watch) = Watch::database();
    let clock = Arc::new(RunClock::new(watch.clone()));
    let approver = UnhurriedApprover {
        approver: Arc::new(Slow(watch.clone())),
        clock: clock.clone(),
    };
    let scope = run_scope();
    let begin = Timestamp::UNIX_EPOCH;
    watch.pass(MINUTE);
    assert_eq!(clock.now(), begin + MINUTE);
    let ask = || approver.approve(question(), &scope);
    tokio::join!(ask(), ask(), async {
        assert_eq!(clock.now(), begin + MINUTE, "while it is asked");
    });
    assert_eq!(clock.now(), begin + MINUTE);
    watch.pass(MINUTE);
    assert_eq!(clock.now(), begin + 2 * MINUTE);
}

#[tokio::test]
async fn thinking_does_not_use_up_the_time_limit() {
    let user = User {
        thinks: Duration::from_millis(1500),
        ..User::default()
    };
    let bench = bench_with(user, vec![run_program("true", &[]), Turn::Say("done")]);
    let limits = Limits {
        time: Some(Duration::from_millis(1400)),
        ..Limits::default()
    };
    let events = bench.run(request("hi").limits(limits)).await;
    let end = events.last();
    assert!(
        matches!(end, Some(RunEvent::Finished(RunOutcome::Completed { .. }))),
        "{end:?}"
    );
    let asked = bench.user.asked.lock().expect("no crash holds it").len();
    assert_eq!(asked, 1);
}
