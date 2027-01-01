//! When the user is asked.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::{
    protocol::{Action, Approval, ApprovalRequest, Approver, Grant, RunScope},
    test_support::{fake_browser::FakeBrowser, run_scope},
    tools::{AskingBrowser, Browser, BrowserError, NewPage, PageAddress, ServedBy, Showing},
};

/// Refuses everything and writes down what it was asked.
#[derive(Default)]
struct Refuses(Mutex<Vec<ApprovalRequest>>);

#[async_trait]
impl Approver for Refuses {
    async fn approve(&self, request: ApprovalRequest, _: &RunScope) -> Approval {
        self.0.lock().expect("no test broke").push(request);
        Approval::Refused(None)
    }
}

fn page(served_by: ServedBy) -> NewPage {
    NewPage {
        address: PageAddress::new("http://localhost:3000/a").expect("it is here"),
        served_by,
        showing: Showing {
            width: 800,
            height: 600,
            dark: false,
        },
    }
}

#[tokio::test]
async fn only_pages_of_other_programs_need_a_yes() {
    let (real, approver) = (
        Arc::new(FakeBrowser::default()),
        Arc::new(Refuses::default()),
    );
    let browser = AskingBrowser::new(real.clone(), approver.clone());
    let scope = run_scope();
    let own = browser.open(page(ServedBy::ThisRun), &scope).await;
    assert_eq!(own, Ok(()));
    assert!(approver.0.lock().expect("no test broke").is_empty());

    let other = browser.open(page(ServedBy::SomebodyElse), &scope).await;
    assert_eq!(other, Err(BrowserError::Refused(None)));
    assert_eq!(real.opened().len(), 1);
    let asked = approver.0.lock().expect("no test broke");
    let address = "http://localhost:3000/a".into();
    assert_eq!(asked[0].action, Action::OpenPage { address });
    assert_eq!(asked[0].grant, Some(Grant::LocalPort(3000)));
}
