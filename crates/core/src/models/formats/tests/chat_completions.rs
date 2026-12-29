use serde_json::{json, Value};

use super::{info, input, read_all, read_tool, result, user, with_thinking};
use crate::{
    models::{
        formats::chat_completions::{body, ChatDecoder},
        Adjustments, Ending, HiddenThinking, JsonForm, ReplyDecoder, WireFrame,
    },
    protocol::{
        CallId, IntegrationName, ModelError, ModelInput, ReplyEvent, ReplyFormat, StopReason,
        Tokens, ToolArguments, ToolCallRequest, Usage,
    },
};

fn ours() -> IntegrationName {
    IntegrationName("copilot".into())
}

fn sent(input: &ModelInput, adjustments: &Adjustments) -> Value {
    body(input, &info(), adjustments, &ours()).expect("a request")
}

fn asked() -> ModelInput {
    let thinking = json!({ "text": "Hm", "opaque": "o1" });
    let mut input = input(vec![
        user("hello"),
        with_thinking("copilot", &thinking),
        result("c1", "one"),
    ]);
    input.settings.format = ReplyFormat::Json {
        name: "answer".into(),
        schema: json!({ "type": "object" }),
    };
    input
}

#[test]
fn a_request_holds_the_whole_input_in_its_order() {
    let mut input = asked();
    input.tools = vec![read_tool()];
    let body = sent(&input, &Adjustments::default());
    let call = |id: &str, arguments: &str| json!({ "id": id, "type": "function", "function": { "name": "read", "arguments": arguments } });
    let expected = json!([
        { "role": "system", "content": "Be good.\n\nBuild." },
        { "role": "user", "content": "hello" },
        { "role": "user", "content": "<current name=\"todos\">\none open\n</current>" },
        { "role": "assistant", "content": "I read.", "reasoning_text": "Hm", "reasoning_opaque": "o1",
          "tool_calls": [call("c1", r#"{"path":"a"}"#), call("c2", "{\"a\"")] },
        { "role": "tool", "tool_call_id": "c1", "content": "one" },
    ]);
    assert_eq!(body["messages"], expected);
    let tool =
        json!({ "name": "read", "description": "Reads.", "parameters": { "type": "object" } });
    assert_eq!(
        body["tools"],
        json!([{ "type": "function", "function": tool }])
    );
    assert_eq!(
        (&body["max_tokens"], &body["reasoning_effort"]),
        (&json!(500), &json!("xhigh"))
    );
    assert_eq!(body["stream_options"], json!({ "include_usage": true }));
    assert_eq!(body["response_format"]["json_schema"]["name"], "answer");
}

#[test]
fn a_refused_setting_is_sent_in_another_way() {
    let adjustments = Adjustments {
        max_output: Some(Tokens(300)),
        hidden_thinking: HiddenThinking::LeaveOut,
        json: JsonForm::InWords,
        ..Adjustments::default()
    };
    let again = sent(&asked(), &adjustments);
    assert_eq!(
        (&again["max_tokens"], again.get("response_format")),
        (&json!(300), None)
    );
    let system = again["messages"][0]["content"].as_str().expect("a text");
    assert!(system.ends_with(r#"{"type":"object"}"#));
    assert_eq!(again["messages"][3].get("reasoning_opaque"), None);
    let mut info = info();
    info.can.think = false;
    let silent = body(&asked(), &info, &adjustments, &ours());
    assert_eq!(silent.expect("a request").get("reasoning_effort"), None);
}

fn read(frames: &[Value]) -> (Vec<ReplyEvent>, Result<Ending, ModelError>) {
    read_all(ChatDecoder::new(&ours(), &info()), frames)
}

fn piece(answer: u64, delta: Value, reason: Option<&str>) -> Value {
    json!({ "choices": [{ "index": answer, "delta": delta, "finish_reason": reason }] })
}

fn call_piece(place: u64, id: &str, arguments: &str) -> Value {
    json!({ "index": place, "id": id, "function": { "name": "read", "arguments": arguments } })
}

#[test]
fn thinking_is_shown_and_kept() {
    let (events, ending) = read(&[
        piece(0, json!({ "reasoning_text": "Hm", "content": null }), None),
        piece(
            0,
            json!({ "content": "Hi", "reasoning_opaque": "o1" }),
            None,
        ),
        piece(0, json!({}), Some("stop")),
    ]);
    let expected = [
        ReplyEvent::Thinking("Hm".into()),
        ReplyEvent::Text("Hi".into()),
    ];
    assert_eq!(events, expected);
    let kept = ending.expect("it is complete").keep;
    let thinking = json!({ "text": "Hm", "opaque": "o1", "details": [], "is_open": false });
    let data = json!({ "model": "gpt", "thinking": thinking });
    assert_eq!(kept.expect("hidden thinking").data, data);
}

#[test]
fn two_calls_can_arrive_at_the_same_time() {
    let calls = |calls: Value| piece(0, json!({ "tool_calls": calls }), None);
    let (events, ending) = read(&[
        calls(json!([
            call_piece(0, "c1", ""),
            call_piece(1, "c2", "{\"a\"")
        ])),
        calls(json!([{ "index": 1, "function": { "arguments": ":1}" } }])),
        piece(0, json!({}), Some("tool_calls")),
    ]);
    let started = |call: &str| ReplyEvent::ToolCallStarted {
        call: CallId(call.into()),
        name: "read".into(),
    };
    let ready = |call: &str, arguments| {
        ReplyEvent::ToolCallReady(ToolCallRequest {
            call: CallId(call.into()),
            name: "read".into(),
            arguments: ToolArguments::Json(arguments),
        })
    };
    assert_eq!(events[..2], [started("c1"), started("c2")]);
    let complete = [ready("c1", json!({})), ready("c2", json!({ "a": 1 }))];
    assert_eq!(events[4..], complete);
    let stop = ending.expect("it is complete").stop;
    assert_eq!(stop, StopReason::ToolCalls);
}

#[test]
fn a_call_without_an_id_gets_one() {
    let call = json!({ "tool_calls": [call_piece(0, "", "{}")] });
    let (events, _) = read(&[piece(0, call, None)]);
    let has_id = |event: &ReplyEvent| matches!(event, ReplyEvent::ToolCallStarted { call, .. } if !call.0.is_empty());
    assert!(has_id(&events[0]), "{events:?}");
}

#[test]
fn the_usage_comes_after_the_reply() {
    let usage = json!({ "prompt_tokens": 10, "prompt_tokens_details": { "cached_tokens": 4 },
        "completion_tokens": 6, "completion_tokens_details": { "reasoning_tokens": 2 } });
    let used = Usage {
        input: Some(Tokens(10)),
        cached: Some(Tokens(4)),
        output: Some(Tokens(6)),
        thinking: Some(Tokens(2)),
        cost: None,
    };
    let (events, _) = read(&[json!({ "choices": [], "usage": usage })]);
    assert_eq!(events, [ReplyEvent::Usage(used)]);
}

#[test]
fn calls_spread_over_two_answers_stay_apart() {
    let (events, ending) = read(&[
        piece(
            0,
            json!({ "tool_calls": [call_piece(0, "c1", "{}")] }),
            None,
        ),
        piece(
            1,
            json!({ "tool_calls": [call_piece(0, "c2", "{}")] }),
            None,
        ),
        piece(0, json!({}), Some("tool_calls")),
        piece(1, json!({}), Some("stop")),
    ]);
    let ready = events
        .iter()
        .filter(|event| matches!(event, ReplyEvent::ToolCallReady(_)));
    assert_eq!(ready.count(), 2);
    assert_eq!(ending.expect("it is complete").stop, StopReason::ToolCalls);
}

#[test]
fn the_end_says_why() {
    for (reason, expected) in [
        ("stop", StopReason::Finished),
        ("length", StopReason::OutputLimit),
        ("content_filter", StopReason::Refused),
        ("new", StopReason::Other("new".into())),
    ] {
        let ending = read(&[piece(0, json!({}), Some(reason))])
            .1
            .expect("it is complete");
        assert_eq!((ending.stop, ending.keep), (expected, None));
    }
    assert!(matches!(read(&[]).1, Err(ModelError::Temporary(_))));
}

#[test]
fn an_error_and_the_last_mark_are_no_pieces_of_the_reply() {
    let mut decoder = ChatDecoder::new(&ours(), &info());
    let mut feed = |data: &str| {
        decoder.feed(&WireFrame {
            event: None,
            data: data.into(),
        })
    };
    assert_eq!(feed("[DONE]"), Ok(vec![]));
    let failed = feed(r#"{"error":{"message":"Try later."}}"#);
    assert!(matches!(failed, Err(ModelError::Temporary(why)) if why.text == "Try later."));
    assert!(matches!(feed("{"), Err(ModelError::BadReply(_))));
}
