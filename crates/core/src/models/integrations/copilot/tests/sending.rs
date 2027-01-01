use std::sync::Arc;

use serde_json::json;

use super::{copilot, mine};
use crate::{
    models::{
        formats::tests::{done, input, photo, text, user},
        Copilot, Integration,
    },
    protocol::{AskedBy, ModelInput, ModelName, Reply},
    test_support::{
        fake_provider::{locked, status, FakeCredentials, FakeProvider, Recorded},
        run_scope, Watch,
    },
};

/// What Claude, GPT and the rest answer to "hello".
fn answers() -> [(&'static str, &'static str, Recorded); 3] {
    let claude = [
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "hi" } }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": {} }),
    ];
    let other = json!({ "choices": [{ "index": 0, "delta": { "content": "hi" }, "finish_reason": "stop" }] });
    [
        (
            "claude-x",
            "/v1/messages",
            claude.map(|piece| Ok(piece.to_string())).into(),
        ),
        ("gpt-9", "/responses", vec![Ok(text("hi")), Ok(done())]),
        (
            "gemini",
            "/chat/completions",
            vec![Ok(other.to_string()), Ok("[DONE]".into())],
        ),
    ]
}

async fn ask(copilot: &Copilot, model: &str, input: &ModelInput) -> Reply {
    let mut info = copilot.unlisted(&ModelName(model.into()));
    if model == "claude-x" {
        info.can.think = true;
        info.route = Some("messages".into());
    }
    let model = copilot.model(info, mine()).expect("it can be made");
    model.reply(input, &run_scope()).await.expect("a reply")
}

#[tokio::test]
async fn each_model_is_asked_in_its_own_format() {
    let mut input = input(vec![user("hello")]);
    for (model, path, answer) in answers() {
        let provider = Arc::new(FakeProvider::answering(vec![
            Ok(answer.clone()),
            Ok(answer),
        ]));
        let copilot = copilot("mine.ghe.com", &provider);
        for (asked_by, header) in [(AskedBy::User, "user"), (AskedBy::Agent, "agent")] {
            input.asked_by = asked_by;
            assert_eq!(ask(&copilot, model, &input).await.text(), "hi");
            let asked = locked(&provider.asked).pop().expect("a request");
            assert_eq!(asked.url, format!("https://copilot-api.mine.ghe.com{path}"));
            let has =
                |name: &str, value: &str| asked.headers.contains(&(name.into(), value.into()));
            assert!(has("x-initiator", header) && has("openai-intent", "conversation-edits"));
            assert!(has("copilot-integration-id", "copilot-developer-cli"));
            assert_eq!(
                has("anthropic-version", "2023-06-01"),
                path == "/v1/messages"
            );
        }
        let signed = ("authorization".into(), "Bearer a".into());
        assert_eq!(*locked(&provider.signed), [signed]);
    }
}

#[tokio::test]
async fn gpt_reads_the_instructions_as_the_first_message() {
    let [_, (gpt, _, answer), _] = answers();
    let provider = Arc::new(FakeProvider::answering(vec![Ok(answer)]));
    let input = input(vec![user("hello")]);
    ask(&copilot("github.com", &provider), gpt, &input).await;
    let body = provider.body(0);
    let first = &body["input"][0];
    assert_eq!(first["role"], "system");
    assert_eq!(first["content"][0]["type"], "input_text");
    let said = first["content"][0]["text"].as_str().expect("a text");
    assert!(said.contains(&input.instructions[0].text));
    assert_eq!(body["input"][1]["role"], "user");
    assert!(body.get("instructions").is_none());
}

#[tokio::test]
async fn a_refused_setting_is_corrected_and_sent_again() {
    let [(claude, _, answer), ..] = answers();
    let refused = Err(status(
        400,
        "adaptive thinking is not supported on this model",
    ));
    let provider = Arc::new(FakeProvider::answering(vec![refused, Ok(answer)]));
    let mut input = input(vec![user("hello")]);
    input.settings.max_output = None;
    let reply = ask(&copilot("github.com", &provider), claude, &input).await;
    assert_eq!(reply.text(), "hi");
    assert_eq!(provider.body(0)["thinking"]["type"], "adaptive");
    assert_eq!(provider.body(1)["thinking"]["type"], "enabled");
}

#[test]
fn a_sign_in_is_only_sent_to_github() {
    let refused = |host: &str| {
        let credentials = Arc::new(FakeCredentials::holding("{}"));
        let provider = Arc::new(FakeProvider::default());
        Copilot::new(host, "app", provider, credentials, Watch::database().1).is_err()
    };
    for host in [
        "github.com",
        "https://github.com/",
        "my-company.ghe.com",
        "a.b.ghe.com",
    ] {
        assert!(!refused(host), "{host}");
    }
    let bad = [
        "evil.com",
        "ghe.com",
        ".ghe.com",
        "a..ghe.com",
        "evil.com/a.ghe.com",
        "a@b.ghe.com",
        "github.com.evil.com",
        "",
    ];
    for host in bad {
        assert!(refused(host), "{host}");
    }
}

#[tokio::test]
async fn claude_is_marked_for_the_cache_in_the_older_format() {
    let [.., (_, _, answer)] = answers();
    for (model, marks) in [("claude-y", vec![0, 3]), ("gemini", vec![])] {
        let provider = Arc::new(FakeProvider::answering(vec![Ok(answer.clone())]));
        let input = input(vec![user("one"), user("two")]);
        ask(&copilot("github.com", &provider), model, &input).await;
        let messages = provider.body(0)["messages"].clone();
        let messages = messages.as_array().expect("a list");
        let is_marked = |place: &usize| messages[*place].get("copilot_cache_control").is_some();
        let marked: Vec<_> = (0..messages.len()).filter(is_marked).collect();
        assert_eq!(marked, marks, "{model}");
    }
}

#[tokio::test]
async fn a_request_with_a_picture_says_so() {
    let (model, _, answer) = answers()[1].clone();
    for sees in [true, false] {
        let provider = Arc::new(FakeProvider::answering(vec![Ok(answer.clone())]));
        let copilot = copilot("github.com", &provider);
        let mut info = copilot.unlisted(&ModelName(model.into()));
        info.can.see_pictures = sees;
        let input = input(vec![user("look"), photo("c1", "A picture.")]);
        let model = copilot.model(info, mine()).expect("it can be made");
        model.reply(&input, &run_scope()).await.expect("a reply");
        let asked = locked(&provider.asked).pop().expect("a request");
        let header = ("copilot-vision-request".into(), "true".into());
        assert_eq!(asked.headers.contains(&header), sees);
    }
}
