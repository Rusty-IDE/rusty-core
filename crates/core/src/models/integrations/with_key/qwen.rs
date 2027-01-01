//! Qwen, from Alibaba Cloud Model Studio. It also offers models of DeepSeek, GLM, Kimi and MiniMax.
//!
//! There are three offers, each with its own address and keys. A key of one is refused by the others.
//!
//! The rules of the two subscriptions allow only work in coding tools where somebody takes part. Alibaba may block a key
//! that is used for scripts or for work that runs alone. An app should tell the user.
//!
//! Known weakness: its list tells only names. What a model can do is written down here, as Alibaba describes it on
//! 2027-01-01. A model that is not written down gets careful guesses, and is not asked to think more or less.

use serde_json::{json, Value};

use super::service::{careful, listed, schema_in_words, Service};
use crate::protocol::{
    Effort::{self, ExtraHigh, High, Low, Max, Medium},
    ModelInfo, ModelInput,
};

/// The offers of Alibaba.
pub enum Qwen {
    /// Paid by use.
    Api(QwenRegion),
    /// The subscription, for one person or a team. Both have the same address, in Singapore.
    TokenPlan,
    /// The older subscription, which still works.
    CodingPlan,
}

/// Where a key for Qwen was made. It works nowhere else.
///
/// Tokyo and Frankfurt are missing: they have no address for everyone, only one for each workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QwenRegion {
    /// For most people outside China.
    #[default]
    Singapore,
    /// The United States.
    Virginia,
    /// Mainland China.
    Beijing,
    /// Hong Kong.
    HongKong,
}

/// How names of models that chat start. The list also has those that paint, speak or listen.
const CHATS: [&str; 6] = ["auto", "qwen", "deepseek-", "glm-", "kimi-", "minimax-"];

/// Parts of names of models that do not chat, or only about one thing.
const LEFT_OUT: [&str; 20] = [
    "-mt",
    "-vl",
    "asr",
    "audio",
    "character",
    "deep-research",
    "doc",
    "embedding",
    "guard",
    "gui",
    "image",
    "livetranslate",
    "long",
    "ocr",
    "omni",
    "realtime",
    "rerank",
    "tts",
    "video",
    "voice",
];

/// What a model does when it is given a schema.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Schema {
    Accepted,
    /// By some models only while they think.
    Refused,
}

/// Models with the same limits.
struct Family {
    /// How their names start.
    start: &'static str,
    window: u64,
    longest: u64,
    /// Empty for those that think, but cannot be told how much.
    efforts: &'static [Effort],
    schema: Schema,
}

const fn family(
    start: &'static str,
    window: u64,
    longest: u64,
    efforts: &'static [Effort],
    schema: Schema,
) -> Family {
    Family {
        start,
        window,
        longest,
        efforts,
        schema,
    }
}

const MILLION: u64 = 1_000_000;

/// The first one that fits counts, so a longer start comes before a shorter one.
///
/// Where two pages of Alibaba disagree, this has the smaller number.
const FAMILIES: [Family; 21] = [
    // It picks another model for each request.
    family("auto", MILLION, 65_536, &[], Schema::Refused),
    family(
        "qwen4-max",
        MILLION,
        262_144,
        &[Low, High, ExtraHigh],
        Schema::Accepted,
    ),
    family(
        "qwen4-",
        MILLION,
        262_144,
        &[Low, High, ExtraHigh],
        Schema::Refused,
    ),
    family(
        "qwen3.8-max",
        MILLION,
        131_072,
        &[Low, Medium, ExtraHigh],
        Schema::Accepted,
    ),
    family(
        "qwen3.8-flash",
        MILLION,
        131_072,
        &[Low, Medium, ExtraHigh],
        Schema::Accepted,
    ),
    family("qwen3.7-", MILLION, 65_536, &[], Schema::Accepted),
    family(
        "qwen3.6-flash",
        MILLION,
        65_536,
        &[Low, Medium, ExtraHigh],
        Schema::Refused,
    ),
    family("qwen3.6-plus", MILLION, 65_536, &[], Schema::Refused),
    family("qwen3.5-plus", MILLION, 65_536, &[], Schema::Refused),
    family(
        "deepseek-v4.1-flash",
        MILLION,
        65_536,
        &[Low, High, Max],
        Schema::Accepted,
    ),
    family(
        "deepseek-v4-pro-0813",
        MILLION,
        65_536,
        &[Low, High, Max],
        Schema::Refused,
    ),
    family(
        "deepseek-v4-pro",
        MILLION,
        65_536,
        &[High, Max],
        Schema::Accepted,
    ),
    family(
        "deepseek-v4-flash-0731",
        MILLION,
        65_536,
        &[Low, High, Max],
        Schema::Refused,
    ),
    family(
        "glm-5.4",
        1_048_576,
        131_072,
        &[Low, High, Max],
        Schema::Refused,
    ),
    family(
        "glm-5.3",
        202_752,
        16_384,
        &[Low, High, Max],
        Schema::Refused,
    ),
    family("glm-5", 202_752, 16_384, &[High, Max], Schema::Refused),
    family(
        "kimi-k3.1-pro",
        MILLION,
        98_304,
        &[Low, Medium, High, Max],
        Schema::Refused,
    ),
    family(
        "kimi-k3",
        MILLION,
        98_304,
        &[Low, High, Max],
        Schema::Refused,
    ),
    family("kimi-k2.7-code", 262_144, 98_304, &[], Schema::Refused),
    family("kimi-k2", 262_144, 98_304, &[], Schema::Refused),
    family("minimax-m2.5", 196_608, 32_768, &[], Schema::Refused),
];

/// How names of models start that see pictures, as OpenRouter lists them on 2027-01-01. If Alibaba refuses a picture for
/// one of them, the chat goes on without it.
const SEES: [&str; 11] = [
    "qwen4-",
    "qwen3.8-max",
    "qwen3.8-flash",
    "qwen3.7-plus",
    "qwen3.7-flash",
    "qwen3.6-",
    "qwen3.5-plus",
    "deepseek-v4.1-flash",
    "glm-5.4",
    "kimi-k3",
    "kimi-k2.",
];

impl Family {
    fn of(name: &str) -> Option<&'static Self> {
        let name = name.to_lowercase();
        FAMILIES
            .iter()
            .find(|family| name.starts_with(family.start))
    }
}

impl Service for Qwen {
    fn address(&self) -> &str {
        match self {
            Self::Api(QwenRegion::Singapore) => {
                "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"
            }
            Self::Api(QwenRegion::Virginia) => {
                "https://dashscope-us.aliyuncs.com/compatible-mode/v1"
            }
            Self::Api(QwenRegion::Beijing) => "https://dashscope.aliyuncs.com/compatible-mode/v1",
            Self::Api(QwenRegion::HongKong) => {
                "https://cn-hongkong.dashscope.aliyuncs.com/compatible-mode/v1"
            }
            Self::TokenPlan => {
                "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1"
            }
            Self::CodingPlan => "https://coding-intl.dashscope.aliyuncs.com/v1",
        }
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        let name = entry["id"].as_str()?;
        let lower = name.to_lowercase();
        let chats = CHATS.iter().any(|start| lower.starts_with(start));
        if !chats || LEFT_OUT.iter().any(|part| lower.contains(part)) {
            return None;
        }
        let Some(family) = Family::of(name) else {
            return Some(careful(name));
        };
        let (window, longest) = (json!(family.window), json!(family.longest));
        let mut info = listed(entry, &Value::Null, &window, &longest);
        info.efforts = family.efforts.into();
        info.can.think = !info.efforts.is_empty();
        info.can.see_pictures = SEES.iter().any(|start| lower.starts_with(start));
        Some(info)
    }

    fn adapt(&self, body: &mut Value, _input: &ModelInput) {
        let family = Family::of(body["model"].as_str().unwrap_or_default());
        if !family.is_some_and(|family| family.schema == Schema::Accepted) {
            schema_in_words(body);
        }
        // For most models "max_tokens" does not count the thinking. Old models know only that one.
        if let Some(body) = body.as_object_mut().filter(|_| family.is_some()) {
            if let Some(longest) = body.remove("max_tokens") {
                body.insert("max_completion_tokens".into(), longest);
            }
        }
    }
}
