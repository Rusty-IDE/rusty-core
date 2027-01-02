//! Understands what Chrome tells, and says what to do about it.

use reqwest::Url;
use serde_json::{json, Value};
use tokio::time::Instant;

use super::{
    watched::{OpenRequest, State, Watched},
    wire::{Happened, Reaction, DETACHED},
};
use crate::tools::{browser::page_address::local_port, LogKind};

/// Requests that stay open as long as the page does, so nobody waits for them.
const STAY_OPEN: [&str; 3] = ["EventSource", "WebSocket", "Ping"];

/// Writes down what happened. Returns what Chrome has to be told, because it waits for it.
pub fn heard(happened: Happened, watched: &Watched) -> Vec<Reaction> {
    let Happened {
        event,
        about,
        session,
    } = happened;
    let mut state = watched.state();
    let (command, with) = match event.as_str() {
        "Fetch.requestPaused" => document_wanted(&about, &mut state),
        "Page.javascriptDialogOpening" => dialog(&about, &mut state),
        "Target.attachedToTarget" => return opened(&about, &mut state, session),
        _ => {
            only_told(&event, &about, &mut state);
            return Vec::new();
        }
    };
    vec![Reaction {
        command,
        with,
        session,
    }]
}

/// A page, or a frame in it, is about to load. An empty answer leaves the page before in its place.
fn document_wanted(about: &Value, state: &mut State) -> (&'static str, Value) {
    let (id, address) = (&about["requestId"], text(&about["request"]["url"]));
    if may_load(address, state) {
        return ("Fetch.continueRequest", json!({ "requestId": id }));
    }
    let port = Url::parse(address).ok().as_ref().and_then(local_port);
    let what_now = if port.is_some() {
        "Open it with open_page if you need it."
    } else {
        "Only pages on this computer can be opened."
    };
    let notice = format!("The page wanted to load {address}, which was held back. {what_now}");
    state.add(LogKind::Notice, &notice);
    let nothing = json!({ "requestId": id, "responseCode": 204 });
    ("Fetch.fulfillRequest", nothing)
}

fn may_load(address: &str, state: &State) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    // The page made these itself.
    let of_page = matches!(url.scheme(), "about" | "blob" | "data");
    of_page || local_port(&url).is_some_and(|port| state.ports.contains(&port))
}

/// The page stands still until somebody answers.
fn dialog(about: &Value, state: &mut State) -> (&'static str, Value) {
    let only_tells = matches!(text(&about["type"]), "alert" | "beforeunload");
    let yes = only_tells || state.say_yes;
    let said = text(&about["message"]);
    let notice = match (only_tells, yes) {
        (true, _) => format!("The page showed a dialog, which was closed: {said}"),
        (false, true) => format!("The page asked and got the answer yes: {said}"),
        (false, false) => format!(
            "The page asked and got the answer no: {said} (say_yes of use_page answers yes)"
        ),
    };
    state.add(LogKind::Notice, &notice);
    ("Page.handleJavaScriptDialog", json!({ "accept": yes }))
}

/// Something new waits until it may start. Another window that the page opened is closed, because only one can be followed. A
/// script in the background and a tab that the user opened may go on.
fn opened(about: &Value, state: &mut State, session: Option<String>) -> Vec<Reaction> {
    let target = &about["targetInfo"];
    let of_page = ["openerId", "openerFrameId"]
        .iter()
        .any(|opener| target[opener].is_string());
    let is_ours = target["targetId"].as_str() == state.target.as_deref();
    let theirs = about["sessionId"].as_str().map(str::to_owned);
    let start = Reaction {
        command: "Runtime.runIfWaitingForDebugger",
        with: json!({}),
        session: theirs.clone(),
    };
    if text(&target["type"]) == "page" && of_page && !is_ours {
        state.touch();
        // It has to start before it is closed: the page that opened it waits for that. Until it is gone it loads nothing that
        // our page may not load.
        let close = Reaction {
            command: "Target.closeTarget",
            with: json!({ "targetId": target["targetId"] }),
            session,
        };
        let hold = Reaction {
            command: "Fetch.enable",
            with: only_documents(),
            session: theirs,
        };
        return vec![hold, start, close];
    }
    vec![start]
}

/// What `Fetch.enable` gets, so that Chrome asks before it loads a page or a frame.
pub fn only_documents() -> Value {
    json!({ "patterns": [{ "urlPattern": "*", "resourceType": "Document" }] })
}

/// Everything that needs no answer.
fn only_told(event: &str, about: &Value, state: &mut State) {
    match event {
        "Network.requestWillBeSent" => request_began(about, state),
        "Network.responseReceived" => {
            if let Some(request) = state.requests.get_mut(text(&about["requestId"])) {
                request.status = about["response"]["status"].as_u64();
            }
        }
        "Network.loadingFinished" => request_ended(about, None, state),
        "Network.loadingFailed" => {
            let cancelled = about["canceled"].as_bool() == Some(true);
            let why = if cancelled {
                "cancelled"
            } else {
                text(&about["errorText"])
            };
            request_ended(about, Some(why), state);
        }
        "Runtime.consoleAPICalled" | "Runtime.exceptionThrown" | "Log.entryAdded" => {
            printed(event, about, state);
        }
        // Nothing that it loads is ever finished.
        DETACHED if about["targetId"].as_str() == state.target.as_deref() => {
            state.requests.clear();
        }
        "Page.windowOpen" => {
            let notice = format!(
                "The page opened {} in another window, which was closed. Open it with open_page to go on there.",
                text(&about["url"])
            );
            state.add(LogKind::Notice, &notice);
        }
        _ => {}
    }
}

/// What a script printed or broke with, or what Chrome says about the page.
fn printed(event: &str, about: &Value, state: &mut State) {
    let (level, said) = match event {
        "Runtime.consoleAPICalled" => {
            let values = about["args"].as_array().into_iter().flatten();
            let words: Vec<_> = values.map(shown).collect();
            (text(&about["type"]), words.join(" "))
        }
        "Runtime.exceptionThrown" => {
            let details = &about["exceptionDetails"];
            let what = text(&details["exception"]["description"]);
            let what = if what.is_empty() {
                text(&details["text"])
            } else {
                what
            };
            ("error", what.to_owned())
        }
        _ => {
            let entry = &about["entry"];
            // Failed requests are known already.
            if text(&entry["source"]) == "network" {
                return;
            }
            (text(&entry["level"]), text(&entry["text"]).to_owned())
        }
    };
    let kind = match level {
        "error" | "assert" => LogKind::Error,
        _ => LogKind::Message,
    };
    state.add(kind, &said);
}

fn request_began(about: &Value, state: &mut State) {
    if STAY_OPEN.contains(&text(&about["type"])) {
        return;
    }
    let request = &about["request"];
    let address = text(&request["url"]);
    // Chrome asks for the icon by itself, and most apps in development have none.
    if address.starts_with("data:") || address.ends_with("/favicon.ico") {
        return;
    }
    state.touch();
    let id = text(&about["requestId"]).to_owned();
    // A redirect goes on under the same id.
    if let Some(before) = state.requests.remove(&id) {
        let status = about["redirectResponse"]["status"].as_u64();
        end(OpenRequest { status, ..before }, None, state);
    }
    let request = OpenRequest {
        title: format!("{} {address}", text(&request["method"])),
        began: Instant::now(),
        status: None,
    };
    state.requests.insert(id, request);
}

fn request_ended(about: &Value, problem: Option<&str>, state: &mut State) {
    state.touch();
    if let Some(request) = state.requests.remove(text(&about["requestId"])) {
        end(request, problem, state);
    }
}

fn end(request: OpenRequest, problem: Option<&str>, state: &mut State) {
    let time = request.began.elapsed().as_millis();
    let status = request.status.map(|status| status.to_string());
    // A page that was left cancels what it was loading.
    let failed = problem.is_some_and(|why| why != "cancelled")
        || request.status.is_some_and(|status| status >= 400);
    let how = problem
        .map(str::to_owned)
        .or(status)
        .unwrap_or_else(|| "no status".into());
    let kind = if failed {
        LogKind::FailedRequest
    } else {
        LogKind::Request
    };
    state.add(kind, &format!("{}: {how} ({time} ms)", request.title));
}

/// A value as the console shows it.
fn shown(value: &Value) -> String {
    match (&value["value"], &value["description"]) {
        (Value::String(text), _) | (Value::Null, Value::String(text)) => text.clone(),
        (Value::Null, _) => text(&value["type"]).into(),
        (other, _) => other.to_string(),
    }
}

/// Empty when it is no text.
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
