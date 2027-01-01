use std::time::Duration;

use chrono::DateTime;
use serde_json::{json, Value};

use super::info;
use crate::{
    models::{
        formats::{adjust, error, responses::ResponsesDecoder},
        Adjustments, HiddenThinking, JsonForm, ReplyDecoder, SentPictures, ThinkingForm,
        WireFailure, WireFrame,
    },
    protocol::{Detail, IntegrationName, ModelError, Tokens},
    test_support::fake_provider::status,
};

fn read_error(frame: &Value) -> ModelError {
    let mut decoder = ResponsesDecoder::new(&IntegrationName("codex".into()), &info());
    let frame = WireFrame {
        event: None,
        data: frame.to_string(),
    };
    decoder.feed(&frame).expect_err("it is an error")
}

#[test]
fn an_error_in_the_answer_keeps_its_text() {
    let detail = |text: &str| Detail { text: text.into() };
    let failed = json!({ "type": "response.failed", "response": { "error": {
        "code": "server_error", "message": "Try later." } } });
    assert_eq!(
        read_error(&failed),
        ModelError::Temporary(detail("Try later."))
    );
    let at_top = json!({ "type": "error", "message": "Try later." });
    assert_eq!(
        read_error(&at_top),
        ModelError::Temporary(detail("Try later."))
    );
    let long = json!({ "type": "error", "error": { "code": "context_length_exceeded",
        "message": "Your input is longer than the maximum context length of 272,000 tokens." } });
    let limit = Some(Tokens(272_000));
    assert_eq!(read_error(&long), ModelError::WindowFull { limit });
    let silent = read_error(&json!({ "type": "error", "status": 7 }));
    assert!(
        matches!(silent, ModelError::Temporary(detail) if detail.text.contains("\"status\":7"))
    );
}

#[test]
fn a_refused_request_says_what_to_do() {
    let limit = r#"{"error":{"type":"usage_limit_reached","resets_in_seconds":3735}}"#;
    let retry_after = Some(Duration::from_secs(3735));
    assert_eq!(
        error(&status(429, limit)),
        ModelError::RateLimited { retry_after }
    );
    let limit = r#"{"error":{"type":"usage_limit_reached","resets_at":1798650300}}"#;
    let until = DateTime::from_timestamp(1_798_650_300, 0);
    assert!(until.is_some());
    assert_eq!(error(&status(429, limit)), ModelError::UsedUp { until });
    let month = r#"{"error":{"code":"quota_exceeded","message":"no quota"}}"#;
    let until = None;
    assert_eq!(error(&status(402, month)), ModelError::UsedUp { until });
    let missing = r#"{"detail":"The 'x' model is not supported when using Codex."}"#;
    assert!(matches!(
        error(&status(400, missing)),
        ModelError::ModelNotAvailable(_)
    ));
    let plan = r#"{"error":{"type":"usage_not_included","message":"Upgrade."}}"#;
    let refused = ModelError::BadRequest(Detail {
        text: "Upgrade.".into(),
    });
    assert_eq!(error(&status(403, plan)), refused);
    assert_eq!(error(&status(401, "")), ModelError::SignInNeeded);
    assert!(matches!(
        error(&status(503, "busy")),
        ModelError::Temporary(_)
    ));
    assert!(matches!(error(&status(408, "")), ModelError::Temporary(_)));
    let bad = error(&status(400, "what?"));
    assert_eq!(
        bad,
        ModelError::BadRequest(Detail {
            text: "HTTP 400: what?".into()
        })
    );
    assert!(matches!(
        error(&WireFailure::TimedOut),
        ModelError::Temporary(_)
    ));
}

#[test]
fn only_refused_thinking_is_adjusted() {
    let first = Adjustments::default();
    let refused = status(400, "invalid_encrypted_content");
    let better = adjust(&refused, &first).expect("a better request");
    assert_eq!(better.hidden_thinking, HiddenThinking::LeaveOut);
    assert_eq!(adjust(&refused, &better), None);
    assert_eq!(adjust(&status(400, "other"), &first), None);
    assert_eq!(adjust(&WireFailure::TimedOut, &first), None);
}

#[test]
fn each_refused_setting_is_changed_once() {
    let changed = |change: fn(&mut Adjustments)| {
        let mut adjustments = Adjustments::default();
        change(&mut adjustments);
        adjustments
    };
    let moved = "messages.1.content.0: the block is bound to a different conversation";
    let since = changed(|to| to.hidden_thinking = HiddenThinking::SinceRequest);
    let without = changed(|to| to.hidden_thinking = HiddenThinking::LeaveOut);
    let shorter = changed(|to| to.max_output = Some(Tokens(32_000)));
    let in_words = changed(|to| to.json = JsonForm::InWords);
    let other = changed(|to| to.thinking = ThinkingForm::Other);
    let refusals = [
        (moved, &since),
        (
            "messages.1.content.0: Invalid `signature` in `thinking` block",
            &without,
        ),
        (
            "max_tokens: 64000 > 32,000, which is the maximum allowed number",
            &shorter,
        ),
        (
            "output_config.format.schema: 'minimum' is not supported",
            &in_words,
        ),
        ("response_format is not supported", &in_words),
        ("Schema is too complex for compilation.", &in_words),
        (
            r#""thinking.type.enabled" is not supported for this model"#,
            &other,
        ),
        ("adaptive thinking is not supported on this model", &other),
    ];
    for (body, better) in refusals {
        let refused = status(400, body);
        let first = adjust(&refused, &Adjustments::default());
        assert_eq!(first.as_ref(), Some(better), "{body}");
        let again = (better == &since).then(|| without.clone());
        assert_eq!(adjust(&refused, better), again, "{body}");
    }
}

#[test]
fn refused_pictures_are_left_out_step_by_step() {
    for body in [
        "No endpoints found that support image input",
        "Too many images in request",
    ] {
        let refused = status(400, body);
        let newest = adjust(&refused, &Adjustments::default()).expect("a better request");
        assert_eq!(newest.pictures, SentPictures::OnlyNewest, "{body}");
        let none = adjust(&refused, &newest).expect("a better request");
        assert_eq!(none.pictures, SentPictures::LeaveOut, "{body}");
        assert_eq!(adjust(&refused, &none), None, "{body}");
    }
}

#[test]
fn every_provider_says_the_window_in_its_own_way() {
    let anthropic = r#"{"type":"error","error":{"type":"invalid_request_error",
        "message":"prompt is too long: 213000 tokens > 200000 maximum"}}"#;
    let copilot = r#"{"error":{"code":"model_max_prompt_tokens_exceeded",
        "message":"prompt token count of 130000 exceeds the limit of 128000"}}"#;
    let deepseek = r#"{"error":{"type":"invalid_request_error","code":"invalid_request_error",
        "message":"This model's maximum context length is 131072 tokens. However, you requested 140000 tokens."}}"#;
    let qwen = r#"{"request_id":"1","code":"InvalidParameter",
        "message":"<400> InternalError.Algo.InvalidParameter: Range of input length should be [1, 991808]"}"#;
    let all = [
        (anthropic, 200_000),
        (copilot, 128_000),
        (deepseek, 131_072),
        (qwen, 991_808),
    ];
    for (body, limit) in all {
        let limit = Some(Tokens(limit));
        assert_eq!(error(&status(400, body)), ModelError::WindowFull { limit });
    }
    let refused = r#"{"error":{"code":"model_not_supported","message":"Not here."}}"#;
    let refused = error(&status(400, refused));
    assert!(matches!(refused, ModelError::ModelNotAvailable(_)));
}

#[test]
fn qwen_says_how_long_a_reply_may_be() {
    for name in ["max_tokens", "max_completion_tokens"] {
        let refused = status(400, &format!("Range of {name} should be [1, 32000]"));
        let better = adjust(&refused, &Adjustments::default()).expect("a better request");
        assert_eq!(better.max_output, Some(Tokens(32_000)));
        assert_eq!(adjust(&refused, &better), None);
    }
}

/// Its messages are from Alibaba's documentation.
#[test]
fn qwen_has_one_code_for_several_limits() {
    let said = |message: &str| {
        let body = json!({ "error": { "code": "insufficient_quota", "message": message } });
        error(&status(429, &body.to_string()))
    };
    let used_up = [
        "Your token-plan quota has been exhausted.",
        "hour allocated quota exceeded",
        "week allocated quota exceeded",
        "month allocated quota exceeded",
    ];
    for message in used_up {
        assert_eq!(
            said(message),
            ModelError::UsedUp { until: None },
            "{message}"
        );
    }
    let too_fast = [
        "concurrency allocated quota exceeded",
        "usage allocated quota exceeded. please try again later.",
        "Allocated quota exceeded, please increase your quota limit.",
    ];
    for message in too_fast {
        let busy = ModelError::RateLimited { retry_after: None };
        assert_eq!(said(message), busy, "{message}");
    }
    // Waiting does not help here.
    for message in [
        "Free allocated quota exceeded.",
        "You exceeded your current quota.",
    ] {
        assert!(
            matches!(said(message), ModelError::BadRequest(_)),
            "{message}"
        );
    }
    let team_only = r#"{"code":"AccessDenied.Unpurchased","message":"Access to model denied."}"#;
    let team_only = error(&status(403, team_only));
    assert!(matches!(team_only, ModelError::ModelNotAvailable(_)));
}
