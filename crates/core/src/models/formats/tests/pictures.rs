//! Where a picture is in each format.

use serde_json::json;

use super::{info, input, photo, result, user};
use crate::{
    models::{
        formats::{
            chat_completions,
            messages::{self, ClaudeThinking},
            responses,
        },
        Adjustments,
    },
    protocol::{IntegrationName, ModelInfo},
};

fn ours() -> IntegrationName {
    IntegrationName("copilot".into())
}

fn sees() -> ModelInfo {
    let mut info = info();
    info.can.see_pictures = true;
    info
}

#[test]
fn claude_gets_a_picture_in_the_result() {
    let input = input(vec![user("look"), photo("c1", "A picture.")]);
    let info = sees();
    let thinking = ClaudeThinking::Adaptive;
    let body = messages::body(&input, &info, &Adjustments::default(), &ours(), thinking);
    let body = body.expect("a request");
    let content = body["messages"][0]["content"].as_array().expect("parts");
    let result = content.iter().find(|part| part["type"] == "tool_result");
    let source = json!({ "type": "base64", "media_type": "image/jpeg", "data": "AAAA" });
    let expected = json!([
        { "type": "text", "text": "A picture." },
        { "type": "image", "source": source },
    ]);
    assert_eq!(result.expect("a result")["content"], expected);
}

#[test]
fn in_chat_completions_pictures_follow_after_all_results_of_a_reply() {
    let input = input(vec![
        user("look"),
        photo("c1", "one"),
        result("c2", "two"),
        photo("c3", "three"),
        user("go on"),
        photo("c4", "four"),
    ]);
    let info = sees();
    let body =
        chat_completions::body(&input, &info, &Adjustments::default(), &ours()).expect("a request");
    let messages = body["messages"].as_array().expect("messages");
    let kinds: Vec<_> = messages
        .iter()
        .map(|message| {
            let parts = message["content"].as_array().map_or(0, Vec::len);
            (message["role"].as_str().unwrap_or_default(), parts)
        })
        .collect();
    let (said, answered) = (("user", 0), ("tool", 0));
    let expected = [
        ("system", 0),
        said,
        answered,
        answered,
        answered,
        ("user", 3),
        said,
        said,
        answered,
        ("user", 2),
    ];
    assert_eq!(kinds, expected);
    let address = &messages[5]["content"][1]["image_url"]["url"];
    assert_eq!(address, "data:image/jpeg;base64,AAAA");
}

#[test]
fn gpt_gets_a_picture_in_the_result() {
    let info = sees();
    let input = input(vec![photo("c1", "A picture.")]);
    let body = responses::body(&input, &info, &Adjustments::default(), &ours());
    let body = body.expect("a request");
    let items = body["input"].as_array().expect("items");
    let result = items.iter().find(|item| item["call_id"] == "c1");
    let expected = json!([
        { "type": "input_text", "text": "A picture." },
        { "type": "input_image", "image_url": "data:image/jpeg;base64,AAAA" },
    ]);
    assert_eq!(result.expect("a result")["output"], expected);
}
