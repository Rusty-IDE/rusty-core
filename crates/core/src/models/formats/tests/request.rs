use serde_json::{json, Value};
use uuid::Uuid;

use super::{info, input, thoughtful_reply, user};
use crate::{
    models::{formats::responses::body, Adjustments},
    protocol::{IntegrationName, ModelInfo, ModelInput, ModelName, ReplyFormat},
};

fn sent(input: &ModelInput, info: &ModelInfo, integration: &str) -> Value {
    let integration = IntegrationName(integration.into());
    body(input, info, &Adjustments::default(), &integration).expect("a request")
}

#[test]
fn a_request_holds_the_whole_input_in_its_order() {
    let mut input = input(vec![user("hello"), thoughtful_reply()]);
    input.settings.format = ReplyFormat::Json {
        name: "answer".into(),
        schema: json!({ "type": "object" }),
    };
    let body = sent(&input, &info(), "codex");
    assert_eq!(body["instructions"], "Be good.\n\nBuild.");
    let thinking = json!({ "effort": "xhigh", "summary": "auto" });
    assert_eq!(body["reasoning"], thinking);
    assert_eq!(body["prompt_cache_key"], Uuid::from_u128(2).to_string());
    assert_eq!(
        (&body["store"], &body["stream"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(body["parallel_tool_calls"], true);
    assert_eq!(body["max_output_tokens"], 500);
    assert_eq!(body["text"]["format"]["name"], "answer");
    let reasoning =
        |text: &str| json!({ "type": "reasoning", "summary": [], "encrypted_content": text });
    let user =
        |text: &str| json!({ "role": "user", "content": [{ "type": "input_text", "text": text }] });
    let expected = json!([
        user("hello"),
        user("<current name=\"todos\">\none open\n</current>"),
        reasoning("secret thought"),
        { "type": "message", "role": "assistant",
          "content": [{ "type": "output_text", "text": "I read.", "annotations": [] }] },
        { "type": "function_call", "call_id": "c1", "name": "read", "arguments": r#"{"path":"a"}"# },
        reasoning("password=hunter2secret"),
        { "type": "function_call", "call_id": "c2", "name": "read", "arguments": "{\"a\"" },
    ]);
    assert_eq!(body["input"], expected);
}

#[test]
fn a_model_that_cannot_think_is_not_asked_to() {
    let mut info = info();
    info.can.think = false;
    assert_eq!(sent(&input(vec![]), &info, "codex").get("reasoning"), None);
}

#[test]
fn hidden_thinking_goes_only_to_the_model_that_had_it() {
    let input = input(vec![thoughtful_reply()]);
    let other_model = ModelInfo {
        name: ModelName("other".into()),
        ..info()
    };
    for (info, integration) in [(other_model, "codex"), (info(), "openai")] {
        let body = sent(&input, &info, integration).to_string();
        assert!(!body.contains("secret thought"), "{body}");
    }
}
