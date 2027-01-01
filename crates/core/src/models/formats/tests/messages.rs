use serde_json::{json, Value};

use super::{info, input, read_all, read_tool, result, thoughtful_reply, user, with_thinking};
use crate::{
    models::{
        formats::messages::{body, ClaudeThinking, MessagesDecoder},
        Adjustments, Ending, HiddenThinking, JsonForm, ThinkingForm,
    },
    protocol::{
        CallId, Effort, Entry, HistoryItem, IntegrationName, ModelError, ModelInput, ReplyEvent,
        ReplyFormat, ReplyPart, StopReason, Tokens, ToolArguments, ToolCallRequest, Usage,
    },
};

fn ours() -> IntegrationName {
    IntegrationName("copilot".into())
}

fn sent(input: &ModelInput, adjustments: &Adjustments, thinking: ClaudeThinking) -> Value {
    body(input, &info(), adjustments, &ours(), thinking).expect("a request")
}

fn sent_first(input: &ModelInput) -> Value {
    sent(input, &Adjustments::default(), ClaudeThinking::Adaptive)
}

fn thought() -> Value {
    json!({ "type": "thinking", "thinking": "Hm", "signature": "s1" })
}

#[test]
fn a_request_holds_the_whole_input_in_its_order() {
    let input = input(vec![
        user("hello"),
        with_thinking("copilot", &json!([thought()])),
        result("c1", "one"),
        result("c2", ""),
        user("go on"),
    ]);
    let body = sent_first(&input);
    let mark = json!({ "type": "ephemeral" });
    let text = |text: &str| json!({ "type": "text", "text": text });
    let marked = |mut part: Value| {
        part["cache_control"] = mark.clone();
        part
    };
    let call = |id: &str, input: Value| json!({ "type": "tool_use", "id": id, "name": "read", "input": input });
    let answer =
        |id: &str, text: &str| json!({ "type": "tool_result", "tool_use_id": id, "content": text });
    let system = json!([text("Be good."), marked(text("Build."))]);
    assert_eq!(body["system"], system);
    let expected = json!([
        { "role": "user", "content": [marked(text("hello"))] },
        { "role": "assistant", "content": [
            thought(), text("I read."), call("c1", json!({ "path": "a" })), call("c2", json!({ "broken": "{\"a\"" })),
        ]},
        { "role": "user", "content": [
            answer("c1", "one"), answer("c2", ""), text("go on"),
            marked(text("<current name=\"todos\">\none open\n</current>")),
        ]},
    ]);
    assert_eq!(body["messages"], expected);
}

#[test]
fn a_request_holds_the_tools_and_the_settings() {
    let mut input = input(vec![user("hello")]);
    input.tools = vec![read_tool()];
    let body = sent_first(&input);
    let tool =
        json!({ "name": "read", "description": "Reads.", "input_schema": { "type": "object" } });
    assert_eq!(body["tools"], json!([tool]));
    assert_eq!(
        (&body["max_tokens"], &body["stream"]),
        (&json!(500), &json!(true))
    );
    let adaptive = json!({ "type": "adaptive", "display": "summarized" });
    assert_eq!(body["thinking"], adaptive);
    assert_eq!(body["output_config"], json!({ "effort": "xhigh" }));
}

#[test]
fn a_model_with_a_budget_gets_a_part_of_its_longest_reply() {
    let mut input = input(vec![user("hello")]);
    let mut budget = |longest: u64, effort| {
        input.settings.max_output = Some(Tokens(longest));
        input.settings.effort = effort;
        let body = sent(&input, &Adjustments::default(), ClaudeThinking::Budget);
        assert_eq!(body.get("output_config"), None);
        body["thinking"]["budget_tokens"].as_u64()
    };
    assert_eq!(budget(9_024, Some(Effort::High)), Some(8_000));
    assert_eq!(budget(9_024, Some(Effort::Medium)), Some(4_000));
    assert_eq!(budget(9_024, Some(Effort::Low)), Some(2_000));
    assert_eq!(budget(64_000, Some(Effort::Max)), Some(32_000));
    assert_eq!(budget(2_048, Some(Effort::High)), Some(1_024));
    assert_eq!(budget(2_047, Some(Effort::High)), None);
    assert_eq!(budget(9_024, None), None);
}

#[test]
fn a_refused_setting_is_sent_in_another_way() {
    let mut input = input(vec![
        with_thinking("copilot", &json!([thought()])),
        user("go"),
    ]);
    input.settings.max_output = Some(Tokens(9_024));
    let schema = json!({ "type": "object" });
    input.settings.format = ReplyFormat::Json {
        name: "answer".into(),
        schema: schema.clone(),
    };
    let form = json!({ "effort": "xhigh", "format": { "type": "json_schema", "schema": schema } });
    assert_eq!(sent_first(&input)["output_config"], form);
    let adjustments = Adjustments {
        max_output: Some(Tokens(5_024)),
        thinking: ThinkingForm::Other,
        hidden_thinking: HiddenThinking::SinceRequest,
        json: JsonForm::InWords,
        ..Adjustments::default()
    };
    let body = sent(&input, &adjustments, ClaudeThinking::Adaptive);
    assert_eq!(body["max_tokens"], 5_024);
    assert_eq!(
        body["thinking"],
        json!({ "type": "enabled", "budget_tokens": 4_000 })
    );
    assert_eq!(body.get("output_config"), None);
    let words = body["system"][2]["text"].as_str().expect("a third text");
    assert!(words.ends_with(r#"{"type":"object"}"#));
    assert!(!body["messages"].to_string().contains("signature"));
    let back = sent(&input, &adjustments, ClaudeThinking::Budget);
    assert_eq!(back["thinking"]["type"], "adaptive");
}

#[test]
fn nothing_is_sent_that_anthropic_refuses() {
    let odd_id = CallId("a|b.c-d".into());
    let mut reply = thoughtful_reply();
    if let HistoryItem::Entry(Entry::Reply(reply)) = &mut reply {
        reply.parts = vec![ReplyPart::ToolCall(ToolCallRequest {
            call: odd_id,
            name: "read".into(),
            arguments: ToolArguments::Json(json!(7)),
        })];
    }
    let mut silent = with_thinking("copilot", &json!([thought()]));
    if let HistoryItem::Entry(Entry::Reply(reply)) = &mut silent {
        reply.parts.truncate(1);
    }
    let mut input = input(vec![
        user(" "),
        reply,
        result("a|b.c-d", "x"),
        silent,
        user("go"),
    ]);
    input.changing.clear();
    let messages = sent_first(&input)["messages"].clone();
    let roles: Vec<_> = messages
        .as_array()
        .expect("a list")
        .iter()
        .map(|one| &one["role"])
        .collect();
    assert_eq!(roles, ["assistant", "user"]);
    let call = &messages[0]["content"][0];
    assert_eq!(
        (&call["id"], &call["input"]),
        (&json!("a_b_c-d"), &json!({ "value": 7 }))
    );
    assert_eq!(messages[1]["content"][0]["tool_use_id"], "a_b_c-d");
}

fn read(frames: &[Value]) -> (Vec<ReplyEvent>, Result<Ending, ModelError>) {
    read_all(MessagesDecoder::new(&ours(), &info()), frames)
}

fn start(place: u64, block: Value) -> Value {
    json!({ "type": "content_block_start", "index": place, "content_block": block })
}

fn delta(place: u64, delta: Value) -> Value {
    json!({ "type": "content_block_delta", "index": place, "delta": delta })
}

fn stop(place: u64) -> Value {
    json!({ "type": "content_block_stop", "index": place })
}

fn end(reason: &str) -> Value {
    json!({ "type": "message_delta", "delta": { "stop_reason": reason }, "usage": { "output_tokens": 9 } })
}

#[test]
fn thinking_is_shown_and_kept_as_it_came() {
    let redacted = json!({ "type": "redacted_thinking", "data": "x" });
    let thinking = |text: &str| json!({ "type": "thinking_delta", "thinking": text });
    let empty = json!({ "type": "thinking", "thinking": "", "signature": "" });
    let (events, ending) = read(&[
        start(0, empty),
        delta(0, thinking("")),
        delta(0, thinking("Hm")),
        delta(0, json!({ "type": "signature_delta", "signature": "s1" })),
        stop(0),
        start(1, redacted.clone()),
        stop(1),
        delta(2, json!({ "type": "text_delta", "text": "Hi" })),
        end("end_turn"),
    ]);
    let shown = |text: &str| ReplyEvent::Thinking(text.into());
    let expected = [shown("Hm"), shown("\n\n"), ReplyEvent::Text("Hi".into())];
    assert_eq!(events[..3], expected);
    let kept = ending.expect("it is complete").keep;
    let kept = kept.expect("hidden thinking");
    let data = json!({ "model": "gpt", "thinking": [thought(), redacted] });
    assert_eq!((kept.integration, kept.data), (ours(), data));
}

#[test]
fn a_call_arrives_in_pieces() {
    let piece = |json: &str| json!({ "type": "input_json_delta", "partial_json": json });
    let block = json!({ "type": "tool_use", "id": "c1", "name": "read", "input": {} });
    let (events, ending) = read(&[
        json!({ "type": "ping" }),
        start(3, block),
        delta(3, piece("{\"a\"")),
        delta(3, piece(":1}")),
        stop(3),
        end("tool_use"),
    ]);
    let (call, name) = (CallId("c1".into()), String::from("read"));
    let argument = |piece: &str| ReplyEvent::ToolCallArguments {
        call: call.clone(),
        piece: piece.into(),
    };
    let started = ReplyEvent::ToolCallStarted {
        call: call.clone(),
        name: name.clone(),
    };
    let (first, second) = (argument("{\"a\""), argument(":1}"));
    let ready = ReplyEvent::ToolCallReady(ToolCallRequest {
        call,
        name,
        arguments: ToolArguments::Json(json!({ "a": 1 })),
    });
    assert_eq!(events[..4], [started, first, second, ready]);
    let stop = ending.expect("it is complete").stop;
    assert_eq!(stop, StopReason::ToolCalls);
}

#[test]
fn the_input_counts_what_the_cache_had() {
    let usage = json!({ "input_tokens": 5, "cache_read_input_tokens": 20,
        "cache_creation_input_tokens": 3, "output_tokens": 1 });
    let begin = json!({ "type": "message_start", "message": { "usage": usage } });
    let used = |output| {
        ReplyEvent::Usage(Usage {
            input: Some(Tokens(28)),
            cached: Some(Tokens(20)),
            output: Some(Tokens(output)),
            ..Usage::default()
        })
    };
    let silent = json!({ "type": "message_delta", "delta": {}, "usage": {} });
    let events = read(&[begin, end("end_turn"), silent]).0;
    assert_eq!(events, [used(1), used(9), used(9)]);
}

#[test]
fn the_end_says_why() {
    for (reason, expected) in [
        ("end_turn", StopReason::Finished),
        ("stop_sequence", StopReason::Finished),
        ("max_tokens", StopReason::OutputLimit),
        ("model_context_window_exceeded", StopReason::OutputLimit),
        ("refusal", StopReason::Refused),
        ("new", StopReason::Other("new".into())),
    ] {
        let ending = read(&[end(reason)]).1.expect("it is complete");
        assert_eq!((ending.stop, ending.keep), (expected, None));
    }
    assert!(matches!(read(&[]).1, Err(ModelError::Temporary(_))));
}
