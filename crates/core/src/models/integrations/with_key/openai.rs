//! OpenAI with a key.
//!
//! Known weakness: its list tells only names. What a model can do is written down here by family, so a new family starts
//! with the values of the newest one we know. A window that is too large corrects itself when OpenAI refuses an input.

use serde_json::{json, Value};

use super::service::{listed, Service, USUAL_EFFORTS};
use crate::{
    models::formats::DataFormat,
    protocol::{Effort, ModelInfo},
};

pub struct OpenAi;

/// Parts of names of models that do not chat, and of the oldest ones.
const LEFT_OUT: [&str; 11] = [
    "audio",
    "image",
    "instruct",
    "realtime",
    "search",
    "transcribe",
    "tts",
    "gpt-3",
    "gpt-4-",
    "live",
    "translate",
];

/// How names of models start that only read text. All others see pictures too.
const BLIND: [&str; 5] = [
    "gpt-oss",
    "gpt-6.2-cyber",
    "o1-mini",
    "o1-preview",
    "o3-mini",
];

impl Service for OpenAi {
    fn address(&self) -> &str {
        "https://api.openai.com/v1"
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        let name = entry["id"].as_str()?;
        let chats = name.starts_with("gpt-") || is_o_series(name);
        if !chats || name == "gpt-4" || LEFT_OUT.iter().any(|part| name.contains(part)) {
            return None;
        }
        let family = Family::of(name);
        let mut info = listed(
            entry,
            &Value::Null,
            &json!(family.window),
            &json!(family.longest),
        );
        info.can.think = !family.efforts.is_empty();
        info.efforts = family.efforts;
        info.can.see_pictures = !BLIND.iter().any(|start| name.starts_with(start));
        info.route = Some(DataFormat::Responses.name().into());
        Some(info)
    }
}

/// Models with the same limits.
struct Family {
    window: u64,
    longest: u64,
    efforts: Vec<Effort>,
}

impl Family {
    /// As OpenAI describes its models on 2026-12-27.
    fn of(name: &str) -> Self {
        let is_small = name.contains("-mini") || name.contains("-nano");
        let (window, longest) = match version(name) {
            _ if is_o_series(name) => (200_000, 100_000),
            Some((4, 1)) => (1_047_576, 32_768),
            Some((4, _)) => (128_000, 16_384),
            Some(version) if version < (5, 4) || is_small => (400_000, 128_000),
            Some(_) => (1_050_000, 128_000),
            None => (400_000, 128_000),
        };
        let mut efforts = USUAL_EFFORTS.to_vec();
        match version(name) {
            Some((4, _)) => efforts.clear(),
            Some(version) if version >= (5, 6) => efforts.extend([Effort::ExtraHigh, Effort::Max]),
            Some(version) if version >= (5, 2) => efforts.push(Effort::ExtraHigh),
            Some(_) | None => {}
        }
        Self {
            window,
            longest,
            efforts,
        }
    }
}

/// `o3`, `o4-mini` and so on.
fn is_o_series(name: &str) -> bool {
    let number = name.strip_prefix('o').unwrap_or_default();
    number.starts_with(|first: char| first.is_ascii_digit())
}

/// `(5, 4)` for `gpt-5.4-mini`, and `(4, 0)` for `gpt-4o`. `None` for a name without a number.
fn version(name: &str) -> Option<(u32, u32)> {
    let number = name.strip_prefix("gpt-")?.split('-').next()?;
    let (major, minor) = number.split_once('.').unwrap_or((number, "0"));
    let major = major.trim_end_matches('o').parse().ok()?;
    Some((major, minor.parse().ok()?))
}
