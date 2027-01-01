//! What is done and remembered when something happens on the page.

use serde_json::{json, Value};

use crate::tools::{
    browser::chrome::{heard, Happened, Watched},
    LogKind,
};

fn tell(watched: &Watched, event: &str, about: Value) -> Vec<(&'static str, Value)> {
    let happened = Happened {
        event: event.into(),
        about,
        session: Some("page".into()),
    };
    let reactions = heard(happened, watched).into_iter();
    reactions.map(|one| (one.command, one.with)).collect()
}

fn lines(watched: &Watched) -> Vec<(LogKind, String)> {
    let lines = watched.log(0).into_iter();
    lines.map(|line| (line.kind, line.text)).collect()
}

#[test]
fn a_page_stays_on_the_ports_that_were_opened() {
    let watched = Watched::default();
    watched.state().ports.insert(3000);
    let wants = |address: &str| {
        let about = json!({ "requestId": "r", "request": { "url": address } });
        tell(&watched, "Fetch.requestPaused", about)[0].0
    };
    assert_eq!(wants("http://localhost:3000/next"), "Fetch.continueRequest");
    assert_eq!(wants("about:blank"), "Fetch.continueRequest");
    assert!(lines(&watched).is_empty());
    for address in [
        "https://example.com/",
        "http://localhost:4000/",
        "file:///etc/passwd",
    ] {
        assert_eq!(wants(address), "Fetch.fulfillRequest", "{address}");
    }
    let told = lines(&watched);
    assert!(told[0]
        .1
        .ends_with("Only pages on this computer can be opened."));
    assert!(told[1]
        .1
        .ends_with("Open it with open_page if you need it."));
    assert!(told.iter().all(|(kind, _)| *kind == LogKind::Notice));
}

#[test]
fn a_question_gets_the_answer_no_unless_the_model_said_otherwise() {
    let watched = Watched::default();
    let ask = |kind: &str| {
        let about = json!({ "type": kind, "message": "Delete?" });
        tell(&watched, "Page.javascriptDialogOpening", about)[0].1["accept"] == true
    };
    assert!(ask("alert"));
    assert!(!ask("confirm"));
    watched.state().say_yes = true;
    assert!(ask("confirm"));
    assert!(lines(&watched)[1].1.contains("got the answer no: Delete?"));
}

#[test]
fn a_window_that_the_page_opens_is_closed_and_others_go_on() {
    let watched = Watched::default();
    watched.state().target = Some("ours".into());
    let opened = |target: Value| -> Vec<_> {
        let about = json!({ "sessionId": "new", "targetInfo": target });
        let reactions = tell(&watched, "Target.attachedToTarget", about);
        reactions.into_iter().map(|(command, _)| command).collect()
    };
    let by_page = json!({ "type": "page", "targetId": "a", "openerId": "ours" });
    // Closed before it runs, it would hold up the page that opened it.
    let closed = [
        "Fetch.enable",
        "Runtime.runIfWaitingForDebugger",
        "Target.closeTarget",
    ];
    assert_eq!(opened(by_page), closed);
    let by_user = json!({ "type": "page", "targetId": "b" });
    assert_eq!(opened(by_user), ["Runtime.runIfWaitingForDebugger"]);
    let worker = json!({ "type": "service_worker", "targetId": "c" });
    assert_eq!(opened(worker), ["Runtime.runIfWaitingForDebugger"]);
}

#[tokio::test(start_paused = true)]
async fn requests_are_written_down_when_they_end() {
    let watched = Watched::default();
    let began = |id: &str, kind: &str| {
        let request = json!({ "method": "GET", "url": format!("http://localhost/{id}") });
        let about = json!({ "requestId": id, "type": kind, "request": request });
        tell(&watched, "Network.requestWillBeSent", about);
    };
    let answered = |id: &str, status: u32| {
        let about = json!({ "requestId": id, "response": { "status": status } });
        tell(&watched, "Network.responseReceived", about);
        tell(
            &watched,
            "Network.loadingFinished",
            json!({ "requestId": id }),
        );
    };
    began("good", "Fetch");
    answered("good", 200);
    began("bad", "Fetch");
    answered("bad", 500);
    began("gone", "Script");
    let failed = json!({ "requestId": "gone", "errorText": "net::ERR_FAILED" });
    tell(&watched, "Network.loadingFailed", failed);
    began("stream", "EventSource");
    assert!(watched.state().requests.is_empty());
    let expected = [
        (LogKind::Request, "GET http://localhost/good: 200 (0 ms)"),
        (
            LogKind::FailedRequest,
            "GET http://localhost/bad: 500 (0 ms)",
        ),
        (
            LogKind::FailedRequest,
            "GET http://localhost/gone: net::ERR_FAILED (0 ms)",
        ),
    ];
    assert_eq!(
        lines(&watched),
        expected.map(|(kind, text)| (kind, text.into()))
    );
    assert_eq!(watched.log(2).len(), 1);
}

#[test]
fn what_scripts_print_and_break_with_is_written_down() {
    let watched = Watched::default();
    let printed = json!({ "type": "log", "args": [{ "value": "a" }, { "value": 1 }, { "type": "undefined" }] });
    tell(&watched, "Runtime.consoleAPICalled", printed);
    let thrown = json!({ "exceptionDetails": { "text": "Uncaught", "exception": { "description": "Error: x" } } });
    tell(&watched, "Runtime.exceptionThrown", thrown);
    let network = json!({ "entry": { "source": "network", "level": "error", "text": "404" } });
    tell(&watched, "Log.entryAdded", network);
    let expected = [
        (LogKind::Message, "a 1 undefined".to_owned()),
        (LogKind::Error, "Error: x".to_owned()),
    ];
    assert_eq!(lines(&watched), expected);
}
