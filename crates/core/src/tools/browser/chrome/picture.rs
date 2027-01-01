//! Takes pictures of the page.

use serde_json::{json, Value};

use super::window::Window;
use crate::{
    protocol::{Picture, PictureData, PictureFormat},
    tools::{BrowserError, PictureOf, Showing},
};

/// The longest side of a picture, and the most pixels. Models make larger ones smaller themselves, and some providers
/// refuse them.
const LONGEST_SIDE: f64 = 2_000.0;
const MOST_PIXELS: f64 = 1_600_000.0;

/// How much a small element is enlarged.
const LARGEST_SCALE: f64 = 2.0;

/// How much around an element is seen as well, in pixels of the page.
const AROUND: f64 = 16.0;

/// How good a JPEG is, out of 100. Small text is still sharp.
const QUALITY: u32 = 85;

/// A part of the window, in pixels of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Part {
    /// All of the window.
    pub fn whole(showing: Showing) -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            width: showing.width.into(),
            height: showing.height.into(),
        }
    }

    /// An element with a little around it, as far as it is in the window. `place` has its middle and its size.
    pub fn around(place: &Value, showing: Showing) -> Self {
        let number = |name: &str| place[name].as_f64().unwrap_or_default();
        let side = |middle: f64, size: f64, most: f64| {
            let half = size / 2.0 + AROUND;
            let start = (middle - half).clamp(0.0, most - 1.0);
            (start, (middle + half).clamp(start + 1.0, most) - start)
        };
        let (left, width) = side(number("x"), number("width"), showing.width.into());
        let (top, height) = side(number("y"), number("height"), showing.height.into());
        Self {
            left,
            top,
            width,
            height,
        }
    }

    /// How many pixels of the picture stand for one of the page.
    pub fn scale(&self, largest: f64) -> f64 {
        let by_side = LONGEST_SIDE / self.width.max(self.height);
        let by_pixels = (MOST_PIXELS / (self.width * self.height)).sqrt();
        largest.min(by_side).min(by_pixels)
    }
}

impl Window {
    pub async fn picture(&self, of: PictureOf) -> Result<Picture, BrowserError> {
        let (part, largest) = match of {
            PictureOf::Window => (Part::whole(self.showing()), 1.0),
            PictureOf::Element(element) => {
                let place = self.in_page(element, "scroll", "").await?;
                (Part::around(&place, self.showing()), LARGEST_SCALE)
            }
        };
        let scale = part.scale(largest);
        // Chrome counts from the start of the page, and in the finer pixels of the screen.
        let seen = self.ask("Page.getLayoutMetrics", json!({})).await?;
        let seen = &seen["cssVisualViewport"];
        let scrolled = |name: &str| seen[name].as_f64().unwrap_or_default();
        let finer = self.evaluate("String(devicePixelRatio)").await?;
        let finer = finer.parse().ok().filter(|finer: &f64| *finer > 0.0);
        let clip = json!({
            "x": part.left + scrolled("pageX"),
            "y": part.top + scrolled("pageY"),
            "width": part.width,
            "height": part.height,
            "scale": scale / finer.unwrap_or(1.0),
        });
        let with = json!({ "format": "jpeg", "quality": QUALITY, "clip": clip });
        let taken = self.ask("Page.captureScreenshot", with).await?;
        let data = taken["data"].as_str().filter(|data| !data.is_empty());
        let data =
            data.ok_or_else(|| BrowserError::Failed("The browser took no picture.".into()))?;
        Ok(Picture {
            format: PictureFormat::Jpeg,
            width: pixels(part.width * scale),
            height: pixels(part.height * scale),
            data: PictureData::new(data),
        })
    }
}

/// A side of a picture, which is never longer than [`LONGEST_SIDE`].
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a side is between 1 and 2,000"
)]
fn pixels(side: f64) -> u32 {
    side.round().max(1.0) as u32
}
