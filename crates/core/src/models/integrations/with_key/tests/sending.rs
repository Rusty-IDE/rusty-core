use std::sync::Arc;

use serde_json::{json, Value};

use super::{ask, mine, Create, ANTHROPIC, GO, MISTRAL, OPENAI, OPENROUTER, OWN, ZEN};
use crate::{
    models::{
        formats::tests::{done, input, text, thoughtful_reply, user},
        Integration, KeyProvider,
    },
    protocol::{
        CallId, Cost, Entry, HistoryItem, ModelInfo, ModelInput, ModelName, Reply, StopReason,
        Tokens, ToolOutcome,
    },
    test_support::fake_provider::{locked, FakeProvider, Recorded},
};

fn chat(delta: &Value, finish: &str) -> String {
    json!({ "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] }).to_string()
}

/// "hi" in the format at this path.
pub fn hi(path: &str) -> Recorded {
    match path {
        "/messages" => vec![
            Ok(json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "hi" } }).to_string()),
            Ok(json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": {} }).to_string()),
        ],
        "/responses" => vec![Ok(text("hi")), Ok(done())],
        _ => vec![Ok(chat(&json!({ "content": "hi" }), "stop"))],
    }
}

fn unlisted(provider: &KeyProvider, name: &str) -> ModelInfo {
    provider.unlisted(&ModelName(name.into()))
}

/// Asks once, and gives what was sent.
async fn sent(create: Create, model: &str, input: &ModelInput) -> Value {
    let fake = Arc::new(FakeProvider::answering(vec![Ok(hi("/chat/completions"))]));
    let provider = create(fake.clone());
    let mut info = unlisted(&provider, model);
    info.can.think = true;
    ask(&provider, info, input).await;
    fake.body(0)
}

/// Sends to this address, with only this header as the proof of who asks.
async fn is_sent_to(create: Create, model: &str, address: &str, path: &str, signed: (&str, &str)) {
    let fake = Arc::new(FakeProvider::answering(vec![Ok(hi(path))]));
    let provider = create(fake.clone());
    let input = input(vec![user("hello")]);
    let reply = ask(&provider, unlisted(&provider, model), &input).await;
    assert_eq!(reply.text(), "hi");
    let request = locked(&fake.asked)[0].clone();
    assert_eq!(request.url, format!("{address}{path}"));
    let signed = (signed.0.to_owned(), signed.1.to_owned());
    assert_eq!(*locked(&fake.signed), [signed]);
    let has = |name: &str| request.headers.iter().any(|(header, _)| header == name);
    assert_eq!(has("anthropic-version"), path == "/messages");
    assert_eq!(has("x-opencode-session"), address.contains("opencode"));
    assert_eq!(has("x-title"), address.contains("openrouter"));
}

#[tokio::test]
async fn each_model_is_asked_in_its_format_with_the_key_in_its_place() {
    let (bearer, own) = (("authorization", "Bearer my-key"), ("x-api-key", "my-key"));
    let (chat, zen) = ("/chat/completions", "https://opencode.ai/zen/v1");
    let anthropic = "https://api.anthropic.com/v1";
    is_sent_to(ZEN, "claude-x", zen, "/messages", own).await;
    is_sent_to(ZEN, "gpt-9", zen, "/responses", bearer).await;
    is_sent_to(GO, "glm", "https://opencode.ai/zen/go/v1", chat, bearer).await;
    is_sent_to(
        OPENROUTER,
        "x",
        "https://openrouter.ai/api/v1",
        chat,
        bearer,
    )
    .await;
    is_sent_to(
        OPENAI,
        "gpt-9",
        "https://api.openai.com/v1",
        "/responses",
        bearer,
    )
    .await;
    is_sent_to(ANTHROPIC, "claude-x", anthropic, "/messages", own).await;
    is_sent_to(MISTRAL, "x", "https://api.mistral.ai/v1", chat, bearer).await;
    is_sent_to(OWN, "x", "http://localhost:1/v1", chat, bearer).await;
}

#[tokio::test]
async fn a_saved_format_is_used_before_the_name() {
    let fake = Arc::new(FakeProvider::answering(vec![Ok(hi("/responses"))]));
    let provider = GO(fake.clone());
    let mut info = unlisted(&provider, "muse");
    info.route = Some("responses".into());
    ask(&provider, info.clone(), &input(vec![user("hello")])).await;
    assert!(locked(&fake.asked)[0].url.ends_with("/responses"));
    // Asking a model for hidden thinking that does not think is refused.
    assert!(fake.body(0).get("include").is_none());
    // Without one, the name decides.
    info.route = None;
    info.name = ModelName("gpt-9".into());
    assert!(provider.model(info, mine()).is_ok());
}

#[tokio::test]
async fn openrouter_gets_its_own_settings_and_marks() {
    let plain = sent(OPENROUTER, "deepseek/x", &input(vec![user("one")])).await;
    assert_eq!(plain["reasoning"], json!({ "effort": "xhigh" }));
    assert!(plain.get("reasoning_effort").is_none());
    assert_eq!(plain["session_id"], "00000000-0000-0000-0000-000000000002");
    assert!(plain["messages"][0]["content"].is_string());
    for model in ["anthropic/claude", "~google/gemini"] {
        let mut asked = input(vec![user("one"), user("two")]);
        asked.changing.clear();
        let messages = sent(OPENROUTER, model, &asked).await["messages"].clone();
        let marked =
            |place: usize| messages[place]["content"][0]["cache_control"]["type"] == "ephemeral";
        assert_eq!(
            [marked(0), marked(1), marked(2)],
            [true, false, true],
            "{model}"
        );
        assert_eq!(messages[2]["content"][0]["text"], "two");
    }
}

#[tokio::test]
async fn mistral_gets_only_what_it_accepts() {
    let mut history = vec![user("one"), thoughtful_reply()];
    history.extend(["c1", "Abc123xyZ"].map(|call| {
        let outcome = ToolOutcome::Done {
            text: "done".into(),
            facts: vec![],
        };
        HistoryItem::Entry(Entry::ToolResult {
            call: CallId(call.into()),
            outcome,
        })
    }));
    let body = sent(MISTRAL, "x", &input(history)).await;
    assert!(body.get("stream_options").is_none());
    assert_eq!(
        body["prompt_cache_key"],
        "00000000-0000-0000-0000-000000000002"
    );
    let messages = body["messages"].as_array().expect("messages");
    let place = messages
        .iter()
        .position(|message| message["role"] == "assistant")
        .expect("a reply");
    let id = messages[place]["tool_calls"][0]["id"]
        .as_str()
        .expect("an id");
    assert!(id.len() == 9 && id.chars().all(|letter| letter.is_ascii_alphanumeric()));
    assert_eq!(messages[place + 1]["tool_call_id"], id);
    assert_eq!(messages[place + 2]["tool_call_id"], "Abc123xyZ");
}

/// Lets a model answer, then sends that answer back.
async fn sent_back(create: Create, pieces: Vec<String>) -> (Reply, Value) {
    let answers = vec![
        Ok(pieces.into_iter().map(Ok).collect()),
        Ok(hi("/chat/completions")),
    ];
    let fake = Arc::new(FakeProvider::answering(answers));
    let provider = create(fake.clone());
    let info = unlisted(&provider, "x");
    let mut input = input(vec![user("one")]);
    input.changing.clear();
    let reply = ask(&provider, info.clone(), &input).await;
    input
        .history
        .push(HistoryItem::Entry(Entry::Reply(reply.clone())));
    ask(&provider, info, &input).await;
    (reply, fake.body(1)["messages"][2].clone())
}

#[tokio::test]
async fn openrouters_thinking_goes_back_in_whole_blocks() {
    let details = |details: Value| json!({ "reasoning": "Hm", "reasoning_details": details });
    let pieces = vec![
        chat(
            &details(
                json!([{ "type": "reasoning.text", "index": 0, "text": "H", "signature": null }]),
            ),
            "",
        ),
        chat(
            &details(
                json!([{ "type": "reasoning.text", "index": 0, "text": "m", "signature": "s1" }]),
            ),
            "",
        ),
        chat(
            &details(
                json!([{ "type": "reasoning.text", "index": 0, "text": "", "signature": null }]),
            ),
            "",
        ),
        chat(
            &details(json!([{ "type": "reasoning.text", "index": 2, "text": "Oh" }])),
            "",
        ),
        chat(
            &details(json!([{ "type": "reasoning.encrypted", "index": 1, "data": "x" }])),
            "",
        ),
        chat(&json!({ "content": "hi" }), "stop"),
    ];
    let (_, back) = sent_back(OPENROUTER, pieces).await;
    let expected = json!([
        { "type": "reasoning.text", "index": 0, "text": "Hm", "signature": "s1" },
        { "type": "reasoning.text", "index": 2, "text": "Oh" },
        { "type": "reasoning.encrypted", "index": 1, "data": "x" },
    ]);
    assert_eq!(back["reasoning_details"], expected);
}

#[tokio::test]
async fn openrouter_tells_the_cost() {
    let usage = json!({ "prompt_tokens": 3, "cost": 0.0125 });
    let usage = json!({ "choices": [], "usage": usage }).to_string();
    let pieces = vec![chat(&json!({ "content": "hi" }), "stop"), usage];
    let (reply, _) = sent_back(OPENROUTER, pieces).await;
    assert_eq!(reply.usage.input, Some(Tokens(3)));
    assert_eq!(reply.usage.cost, Some(Cost(12_500)));
}

#[tokio::test]
async fn open_thinking_goes_back_only_where_it_is_wanted() {
    let thinking = chat(&json!({ "reasoning_content": "Hm" }), "");
    let (_, back) = sent_back(
        GO,
        vec![thinking, chat(&json!({ "content": "hi" }), "stop")],
    )
    .await;
    assert_eq!(back["reasoning_content"], "Hm");
    assert!(back.get("reasoning_text").is_none() && back.get("reasoning_details").is_none());

    // Only shown. Nobody asks for it again.
    let thinking = chat(&json!({ "reasoning": "Hm" }), "");
    let (reply, back) = sent_back(
        OWN,
        vec![thinking, chat(&json!({ "content": "hi" }), "stop")],
    )
    .await;
    assert!(reply.keep.is_none());
    assert_eq!(back, json!({ "role": "assistant", "content": "hi" }));
}

#[tokio::test]
async fn mistral_sends_its_text_in_parts() {
    let parts = json!([
        { "type": "thinking", "thinking": [{ "type": "text", "text": "Hm" }] },
        { "type": "text", "text": "hi" },
    ]);
    let (reply, _) = sent_back(
        MISTRAL,
        vec![chat(&json!({ "content": parts }), "model_length")],
    )
    .await;
    assert_eq!(
        (reply.text().as_str(), reply.stop),
        ("hi", StopReason::OutputLimit)
    );
    assert!(format!("{:?}", reply.parts).contains("Thinking(\"Hm\")"));
}
