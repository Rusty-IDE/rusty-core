//! Tells the user what is done on the page, while it is done.

use std::future::Future;

use super::pages::Pages;
use crate::{
    protocol::{LiveEvent, PageNews, RunScope},
    tools::PageTree,
};

/// Does one step and shows it. `why` says why it did not work.
pub async fn step<T, E>(
    title: String,
    work: impl Future<Output = Result<T, E>>,
    why: impl FnOnce(&E) -> String,
    scope: &RunScope,
) -> Result<T, E> {
    tell(PageNews::StepBegan { title }, scope);
    let done = work.await;
    let problem = done.as_ref().err().map(why);
    tell(PageNews::StepEnded { problem }, scope);
    done
}

/// Shows where the page is now, and how it looks.
pub async fn shown(tree: &PageTree, pages: &Pages, scope: &RunScope) {
    // A browser that was just closed shows nothing. The next step says so.
    if let Ok(view) = pages.browser.view().await {
        let (address, title) = (tree.address.clone(), tree.title.clone());
        let news = PageNews::Shown {
            address,
            title,
            view,
        };
        tell(news, scope);
    }
}

fn tell(news: PageNews, scope: &RunScope) {
    if let Some(call) = scope.call.clone() {
        scope.live.send(LiveEvent::Page { call, news });
    }
}
