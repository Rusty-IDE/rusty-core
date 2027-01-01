//! Windows that show what a test wants.

use std::sync::Mutex;

use async_trait::async_trait;

use super::fake_browser::picture;
use crate::{
    protocol::{Picture, RunScope},
    tools::{Act, AppProcess, BrowserError, ByHand, Desktop, PageTree, PictureOf},
};

/// Shows one tree after another: each act goes to the next, and the last one stays. Without any, the app has no window.
#[derive(Default)]
pub struct FakeDesktop {
    /// What is shown.
    pub trees: Mutex<Vec<PageTree>>,
    /// What was pressed, and in which app.
    pub acts: Mutex<Vec<(AppProcess, Act)>>,
    /// What was done with the mouse.
    pub by_hand: Mutex<Vec<ByHand>>,
}

impl FakeDesktop {
    fn go_on(&self) {
        let mut trees = self.trees.lock().expect("no test broke");
        if trees.len() > 1 {
            trees.remove(0);
        }
    }
}

#[async_trait]
impl Desktop for FakeDesktop {
    async fn look(&self, _: AppProcess) -> Result<PageTree, BrowserError> {
        let first = self.trees.lock().expect("no test broke").first().cloned();
        first.ok_or(BrowserError::NoPage)
    }

    async fn act(&self, app: AppProcess, act: Act) -> Result<(), BrowserError> {
        self.acts.lock().expect("no test broke").push((app, act));
        self.go_on();
        Ok(())
    }

    async fn picture(&self, _: AppProcess, of: PictureOf) -> Result<Picture, BrowserError> {
        Ok(match of {
            PictureOf::Window => picture(640, 480),
            PictureOf::Element(_) => picture(100, 50),
        })
    }

    async fn by_hand(&self, _: AppProcess, work: ByHand, _: &RunScope) -> Result<(), BrowserError> {
        self.by_hand.lock().expect("no test broke").push(work);
        self.go_on();
        Ok(())
    }
}
