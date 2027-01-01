//! What a tool tells about the page it uses, while it works. It is only shown, and never saved.

use std::fmt;

use tokio::sync::watch;

use crate::protocol::PictureData;

/// Something the user can follow.
#[derive(Debug, Clone, PartialEq)]
pub enum PageNews {
    /// The tool begins something, such as a click.
    StepBegan {
        /// What, in a few words.
        title: String,
    },
    /// What the same call began last is over.
    StepEnded {
        /// Why it did not work. `None` when it did.
        problem: Option<String>,
    },
    /// This is the page now.
    Shown {
        /// Where it is.
        address: String,
        /// Its title.
        title: String,
        /// How it looks from now on.
        view: PageView,
    },
}

/// How the page looks at a moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFrame {
    /// The width in pixels of the page. The picture may have more or fewer.
    pub width: u32,
    /// The height.
    pub height: u32,
    /// A JPEG.
    pub data: PictureData,
}

/// Follows how a page looks, until its browser is closed. Cheap to clone.
///
/// Only the newest frame is kept, so a slow reader misses some and never falls behind.
#[derive(Clone)]
pub struct PageView(watch::Receiver<Option<PageFrame>>);

impl PageView {
    /// Shows what this sender gives. The browser counts as closed when that is dropped.
    pub fn new(frames: watch::Receiver<Option<PageFrame>>) -> Self {
        Self(frames)
    }

    /// How the page looks now, or looked last. `None` before the first frame.
    pub fn now(&mut self) -> Option<PageFrame> {
        self.0.borrow_and_update().clone()
    }

    /// The next frame after the one that was given out last. `None` when the browser is closed.
    pub async fn next(&mut self) -> Option<PageFrame> {
        loop {
            self.0.changed().await.ok()?;
            if let Some(frame) = self.now() {
                return Some(frame);
            }
        }
    }
}

/// Two are the same when they follow the same browser.
impl PartialEq for PageView {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_channel(&other.0)
    }
}

impl fmt::Debug for PageView {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("PageView")
    }
}
