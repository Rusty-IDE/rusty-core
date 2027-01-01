//! A picture that a tool took.

use std::{fmt, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::protocol::Tokens;

/// How many pixels cost a token. Providers count differently; this is what Claude counts, and most others less.
const PIXELS_FOR_A_TOKEN: u64 = 750;

/// A picture for the model and for the user, such as of a page. Cheap to clone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// How it is written.
    pub format: PictureFormat,
    /// The width in pixels.
    pub width: u32,
    /// The height.
    pub height: u32,
    /// What is in it.
    pub data: PictureData,
}

impl Picture {
    /// About how many tokens it costs.
    pub fn size(&self) -> Tokens {
        let pixels = u64::from(self.width) * u64::from(self.height);
        Tokens(pixels.div_ceil(PIXELS_FOR_A_TOKEN))
    }
}

/// How a picture is written. Every provider whose models can see reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureFormat {
    /// JPEG.
    Jpeg,
}

impl PictureFormat {
    /// Its name on the web.
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
        }
    }
}

/// The bytes of a picture in Base64, as browsers give them and providers want them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureData(Arc<str>);

impl PictureData {
    /// Takes the Base64 text.
    pub fn new(base64: &str) -> Self {
        Self(base64.into())
    }

    /// The Base64 text.
    pub fn base64(&self) -> &str {
        &self.0
    }
}

/// Only the length, because a log with all of it cannot be read.
impl fmt::Debug for PictureData {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{} characters", self.0.len())
    }
}
