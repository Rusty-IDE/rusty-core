use serde_json::{json, Value};

use super::{done, info, read_all};
use crate::{
    models::{formats::responses::ResponsesDecoder, Ending},
    protocol::{
        CallId, IntegrationName, ModelError, ReplyEvent, StopReason, Tokens, ToolArguments, Usage,
    },
};

fn read(frames: &[Value]) -> (Vec<ReplyEvent>, Result<Ending, ModelError>) {
    let ours = IntegrationName("codex".into());
    read_all(ResponsesDecoder::new(&ours, &info()), frames)
}

fn end() -> Value {
    serde_json::from_str(&done()).expect("it is JSON")
}

#[test]
fn a_reply_with_thinking_and_calls_is_read() {
    let item = |kind: &str, place: u64, item: Value| json!({ "type": format!("response.output_item.{kind}"), "output_index": place, "item": item });
    let function = |id: &str, arguments: &str| json!({ "type": "function_call", "call_id": id, "name": "read", "arguments": arguments });
    let reasoning = |text: &str| json!({ "type": "reasoning", "encrypted_content": text });
    let piece = |place: u64| json!({ "type": "response.function_call_arguments.delta", "output_index": place, "delta": "{" });
    let (events, ending) = read(&[
        json!({ "type": "response.reasoning_summary_text.delta", "delta": "Hm" }),
        item("done", 0, reasoning("one")),
        item("added", 1, function("c1", "")),
        item("added", 2, function("c2", "")),
        piece(2),
        item("done", 1, function("c1", "")),
        item("done", 3, reasoning("two")),
        item("done", 2, function("c2", "{\"a\"")),
        end(),
    ]);
    assert_eq!(events[0], ReplyEvent::Thinking("Hm".into()));
    let piece = ReplyEvent::ToolCallArguments {
        call: CallId("c2".into()),
        piece: "{".into(),
    };
    assert_eq!(events[3], piece);
    let mut calls = Vec::new();
    for event in &events {
        if let ReplyEvent::ToolCallReady(call) = event {
            calls.push(call);
        }
    }
    assert_eq!(calls[0].arguments, ToolArguments::Json(json!({})));
    let broken = &calls[1].arguments;
    assert!(matches!(broken, ToolArguments::Broken { text, .. } if text == "{\"a\""));
    let ending = ending.expect("it is complete");
    assert_eq!(ending.stop, StopReason::ToolCalls);
    let kept = json!({ "model": "gpt", "thinking": [
        { "after_calls": 0, "encrypted": "one" }, { "after_calls": 1, "encrypted": "two" },
    ]});
    assert_eq!(ending.keep.expect("something to keep").data, kept);
}

#[test]
fn a_call_that_was_not_announced_keeps_its_id() {
    let item =
        json!({ "type": "function_call", "call_id": "c9", "name": "read", "arguments": "{}" });
    let (events, _) = read(&[json!({ "type": "response.output_item.done", "item": item })]);
    let is_c9 = |event: &ReplyEvent| matches!(event, ReplyEvent::ToolCallReady(call) if call.call.0 == "c9");
    assert!(events.iter().all(is_c9) && events.len() == 1, "{events:?}");
}

#[test]
fn usage_is_read() {
    let (events, ending) = read(&[end()]);
    let usage = Usage {
        input: Some(Tokens(10)),
        cached: Some(Tokens(4)),
        output: Some(Tokens(6)),
        thinking: Some(Tokens(2)),
        cost: None,
    };
    assert_eq!(events, [ReplyEvent::Usage(usage)]);
    assert_eq!(ending.expect("it is complete").keep, None);
}

#[test]
fn two_messages_become_two_paragraphs() {
    let begins = json!({ "type": "response.output_item.added", "item": { "type": "message" } });
    let says = |text: &str| json!({ "type": "response.output_text.delta", "delta": text });
    let (events, _) = read(&[begins.clone(), says("a"), begins, says("b")]);
    let expected = ["a", "\n\n", "b"].map(|text| ReplyEvent::Text(text.into()));
    assert_eq!(events, expected);
}

#[test]
fn shown_thinking_has_paragraphs() {
    let begins = |index: u64| json!({ "type": "response.reasoning_summary_part.added", "summary_index": index });
    let expected = ReplyEvent::Thinking("\n\n".into());
    assert_eq!(read(&[begins(0), begins(1)]).0, [expected]);
}

#[test]
fn a_reply_says_why_it_ended() {
    let incomplete = |why: &str| json!({ "type": "response.incomplete", "response": { "incomplete_details": { "reason": why } } });
    let refusal = json!({ "type": "response.refusal.delta", "delta": "No." });
    for (frames, stop) in [
        (
            vec![incomplete("max_output_tokens")],
            StopReason::OutputLimit,
        ),
        (vec![incomplete("content_filter")], StopReason::Refused),
        (vec![incomplete("new")], StopReason::Other("new".into())),
        (vec![refusal, end()], StopReason::Refused),
    ] {
        assert_eq!(read(&frames).1.expect("it is complete").stop, stop);
    }
}
