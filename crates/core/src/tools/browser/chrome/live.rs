//! Shows the page while it is used.

use serde_json::{json, Value};
use tokio::sync::watch;

use super::wire::{Happened, Reaction};
use crate::protocol::{PageFrame, PictureData};

/// The event with which Chrome tells how the page looks. It comes only when something on the page has changed.
const FRAME: &str = "Page.screencastFrame";

/// The longest side of a frame, and how good it is, out of 100. It is looked at and not read by a model, and there can be many.
const LONGEST_SIDE: u32 = 1_600;
const QUALITY: u32 = 70;

/// Gives frames to everyone who looks.
pub struct Live(watch::Sender<Option<PageFrame>>);

impl Live {
    /// The other end is how the page looks. It ends when this is dropped.
    pub fn new() -> (Self, watch::Receiver<Option<PageFrame>>) {
        let (sender, frames) = watch::channel(None);
        (Self(sender), frames)
    }

    /// Takes a frame, and asks for the next one. Gives back anything else that happened.
    pub fn take(&self, happened: Happened) -> Result<Reaction, Happened> {
        if happened.event != FRAME {
            return Err(happened);
        }
        let Happened { about, session, .. } = happened;
        if let Some(frame) = frame(&about) {
            self.0.send_replace(Some(frame));
        }
        Ok(Reaction {
            command: "Page.screencastFrameAck",
            with: json!({ "sessionId": about["sessionId"] }),
            session,
        })
    }
}

/// What `Page.startScreencast` gets.
pub fn wanted() -> Value {
    json!({
        "format": "jpeg",
        "quality": QUALITY,
        "maxWidth": LONGEST_SIDE,
        "maxHeight": LONGEST_SIDE,
    })
}

fn frame(about: &Value) -> Option<PageFrame> {
    let side = |name: &str| {
        let side = about["metadata"][name].as_f64()?;
        (side >= 1.0).then(|| pixels(side))
    };
    Some(PageFrame {
        width: side("deviceWidth")?,
        height: side("deviceHeight")?,
        data: PictureData::new(about["data"].as_str()?),
    })
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is at least 1, and a page is at most 4,000 wide or high"
)]
fn pixels(side: f64) -> u32 {
    side.round() as u32
}
