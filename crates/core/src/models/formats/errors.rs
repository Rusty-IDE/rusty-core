//! Reads what went wrong.

use std::{sync::LazyLock, time::Duration};

use chrono::DateTime;
use regex::Regex;
use serde_json::Value;

use crate::{
    models::{Adjustments, HiddenThinking, JsonForm, SentPictures, ThinkingForm, WireFailure},
    protocol::{Detail, ModelError, Timestamp, Tokens},
};

/// A failed request in our terms.
pub fn error(failure: &WireFailure) -> ModelError {
    let usual = failure.as_model_error();
    let WireFailure::Status { body, .. } = failure else {
        return usual;
    };
    let said: Value = serde_json::from_str(body).unwrap_or_default();
    known(&said).unwrap_or(usual)
}

/// An error in the middle of an answer. Some providers put its text at the top, others under `error`.
pub fn stream_error(said: &Value) -> ModelError {
    known(said).unwrap_or_else(|| {
        let message = Problem::of(said).message;
        // Without a message, all of it is better than nothing.
        let text = message.map_or_else(|| said.to_string(), str::to_owned);
        ModelError::Temporary(Detail { text })
    })
}

/// What to change when only a setting was refused. Each setting is changed once.
pub fn adjust(failure: &WireFailure, adjustments: &Adjustments) -> Option<Adjustments> {
    let WireFailure::Status { body, .. } = failure else {
        return None;
    };
    let has = |text: &str| body.contains(text);
    let mut better = adjustments.clone();
    if has("invalid_encrypted_content") || has("Invalid `signature`") {
        better.hidden_thinking = HiddenThinking::LeaveOut;
    } else if has("bound to a different conversation") || has("blocks cannot be modified") {
        better.hidden_thinking = match adjustments.hidden_thinking {
            HiddenThinking::Send => HiddenThinking::SinceRequest,
            HiddenThinking::SinceRequest | HiddenThinking::LeaveOut => HiddenThinking::LeaveOut,
        };
    } else if has("thinking.type") || has("adaptive thinking is not supported") {
        better.thinking = ThinkingForm::Other;
    } else if [
        "output_config.format",
        "response_format",
        "Schema is too complex",
    ]
    .into_iter()
    .any(has)
    {
        better.json = JsonForm::InWords;
    } else if PICTURES.into_iter().any(has) {
        better.pictures = match adjustments.pictures {
            SentPictures::Send => SentPictures::OnlyNewest,
            SentPictures::OnlyNewest | SentPictures::LeaveOut => SentPictures::LeaveOut,
        };
    } else if adjustments.max_output.is_none() {
        better.max_output = tokens_in(&LONGEST_REPLY, body);
    }
    (better != *adjustments).then_some(better)
}

/// Words in a refusal of pictures. Each provider has a sentence of its own.
const PICTURES: [&str; 4] = ["image", "Image", "vision is not", "support vision"];

/// The parts of an error that say what it is.
struct Problem<'a> {
    kind: &'a str,
    message: Option<&'a str>,
    resets_in: Option<Duration>,
    resets_at: Option<Timestamp>,
}

impl<'a> Problem<'a> {
    fn of(said: &'a Value) -> Self {
        let error = if said["error"].is_object() {
            &said["error"]
        } else {
            said
        };
        let text = |name: &str| error[name].as_str().filter(|text| !text.is_empty());
        Self {
            // OpenRouter has a number as its code.
            kind: text("code")
                .or_else(|| error["metadata"]["error_type"].as_str())
                .or_else(|| text("type"))
                .unwrap_or_default(),
            message: text("message").or_else(|| text("detail")),
            resets_in: error["resets_in_seconds"].as_u64().map(Duration::from_secs),
            resets_at: error["resets_at"]
                .as_i64()
                .and_then(|at| DateTime::from_timestamp(at, 0)),
        }
    }
}

/// `None` for a kind of problem we do not know.
fn known(said: &Value) -> Option<ModelError> {
    let problem = Problem::of(said);
    let message = problem.message.unwrap_or_default();
    let detail = || Detail {
        text: message.into(),
    };
    match problem.kind {
        "context_length_exceeded" | "model_max_prompt_tokens_exceeded" => {
            Some(window_full(message))
        }
        _ if WINDOW_FULL.iter().any(|text| message.contains(text)) => Some(window_full(message)),
        _ if message.contains("llocated quota exceeded")
            || message.contains("quota has been exhausted") =>
        {
            qwen_quota(message)
        }
        "usage_limit_reached" | "quota_exceeded" if problem.resets_in.is_none() => {
            Some(ModelError::UsedUp {
                until: problem.resets_at,
            })
        }
        "usage_limit_reached" | "quota_exceeded" | "rate_limit_exceeded" => {
            Some(ModelError::RateLimited {
                retry_after: problem.resets_in,
            })
        }
        "model_not_found"
        | "model_not_supported"
        | "ModelNotFound"
        | "AccessDenied.Unpurchased" => Some(ModelError::ModelNotAvailable(detail())),
        "insufficient_quota" | "usage_not_included" | "invalid_prompt" => {
            Some(ModelError::BadRequest(detail()))
        }
        _ if message.contains("model is not supported") => {
            Some(ModelError::ModelNotAvailable(detail()))
        }
        _ => None,
    }
}

/// Parts of messages that say it where the code does not: Anthropic, DeepSeek and Qwen.
const WINDOW_FULL: [&str; 3] = [
    "prompt is too long",
    "maximum context length",
    "Range of input length should be",
];

/// Qwen has one code for a subscription that is used up and for too many requests at once. Only the message differs.
fn qwen_quota(message: &str) -> Option<ModelError> {
    let is_used_up = [
        "hour allocated",
        "week allocated",
        "month allocated",
        "exhausted",
    ];
    if is_used_up.iter().any(|text| message.contains(text)) {
        return Some(ModelError::UsedUp { until: None });
    }
    if message.contains("Free allocated") {
        return Some(ModelError::BadRequest(Detail {
            text: message.into(),
        }));
    }
    Some(ModelError::RateLimited { retry_after: None })
}

fn window_full(message: &str) -> ModelError {
    ModelError::WindowFull {
        limit: tokens_in(&WINDOW, message),
    }
}

type Pattern = LazyLock<Option<Regex>>;

/// The window, as OpenAI, Anthropic, Copilot and Qwen say it.
static WINDOW: Pattern = LazyLock::new(|| {
    let forms = r"(?i)(?:maximum context length (?:is|of) |tokens > |exceeds the limit of |input length should be \[1, ?)([\d,]+)";
    Regex::new(forms).ok()
});

/// The longest reply, as in "max_tokens: 64000 > 32000". Qwen says "Range of max_tokens should be [1, 32000]".
static LONGEST_REPLY: Pattern = LazyLock::new(|| {
    let forms = r"(?:max_tokens: [\d,]+ > |Range of max_\w*tokens should be \[1, ?)([\d,]+)";
    Regex::new(forms).ok()
});

fn tokens_in(pattern: &Pattern, text: &str) -> Option<Tokens> {
    let found = pattern.as_ref()?.captures(text)?;
    found[1].replace(',', "").parse().ok().map(Tokens)
}
