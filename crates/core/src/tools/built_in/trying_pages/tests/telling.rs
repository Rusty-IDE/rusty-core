//! What the user sees while the page is used.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use tokio::time::timeout;

use super::{made_up::orders, real::serve, support::Bench};
use crate::{
    protocol::{PageFrame, PageNews, PageView},
    test_support::fake_browser::FakeBrowser,
    tools::Chrome,
};

/// The news in short: what begins, how it ended, and where the page is.
fn short(news: &PageNews) -> String {
    match news {
        PageNews::StepBegan { title } => title.clone(),
        PageNews::StepEnded { problem: None } => "ok".into(),
        PageNews::StepEnded { problem: Some(why) } => format!("no: {why}"),
        PageNews::Shown { address, title, .. } => format!("{title} at {address}"),
    }
}

#[tokio::test(start_paused = true)]
async fn the_user_is_told_each_step_when_it_begins_and_ends() {
    let bench = Bench::new(Arc::new(FakeBrowser::with(vec![orders()])));
    let steps = json!({ "steps": [
        { "do": "click", "on": "button New" },
        { "do": "expect", "on": "button New", "is": "gone", "seconds": 1 },
        { "do": "click", "on": "button New" },
    ] });
    let page = json!({ "page": "http://localhost:3000/orders" });
    let told = bench.told(page, steps).await;
    let told: Vec<_> = told.iter().map(short).collect();
    let expected = [
        "open http://localhost:3000/orders",
        "ok",
        "Shop at http://localhost:3000/orders",
        "click button New",
        "ok",
        "expect button New gone",
        "no: Not so after 1 seconds. button New is still there.",
        "Shop at http://localhost:3000/orders",
    ];
    assert_eq!(told, expected);
}

/// The view of what was shown last.
fn view(told: &[PageNews]) -> PageView {
    let view = told.iter().rev().find_map(|news| match news {
        PageNews::Shown { view, .. } => Some(view.clone()),
        PageNews::StepBegan { .. } | PageNews::StepEnded { .. } => None,
    });
    view.expect("a page is shown")
}

/// The newest frame, once nothing changes any more.
async fn last_frame(view: &mut PageView) -> Option<PageFrame> {
    let mut last = view.now();
    while let Ok(Some(frame)) = timeout(Duration::from_secs(1), view.next()).await {
        last = Some(frame);
    }
    last
}

async fn is_shown_live(chrome: Chrome) {
    let bench = Bench::new(Arc::new(chrome));
    let address = serve().await;
    let page = json!({ "page": address, "width": 900, "height": 700 });
    let told = bench.told(
        page.clone(),
        json!({ "steps": [{ "do": "scroll", "pixels": 0 }] }),
    );
    let mut watched = view(&told.await);
    let first = last_frame(&mut watched).await.expect("the page is seen");
    assert_eq!((first.width, first.height), (900, 700));
    let second = json!({ "steps": [{ "do": "click", "on": "link Second" }] });
    let told = bench.told(page, second).await;
    assert_eq!(view(&told), watched);
    let after = last_frame(&mut watched).await.expect("the page is seen");
    assert_ne!(first.data, after.data);
    drop(bench);
    let closed = timeout(Duration::from_secs(5), watched.next()).await;
    assert_eq!(closed, Ok(None));
    assert_eq!(watched.now(), Some(after));
}

#[tokio::test]
#[ignore = "needs Chrome"]
async fn real_page_is_shown_live_until_the_browser_closes() {
    is_shown_live(Chrome::unseen().expect("Chrome is installed")).await;
}

#[tokio::test]
#[ignore = "needs Chrome, and shows a window for a moment"]
async fn real_window_that_the_user_sees_is_shown_live_as_well() {
    is_shown_live(Chrome::installed().expect("Chrome is installed")).await;
}
