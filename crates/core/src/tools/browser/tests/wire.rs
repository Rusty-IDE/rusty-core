//! Talking to a made-up Chrome.

use serde_json::{json, Value};
use tokio::io::{duplex, split, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

use crate::tools::{browser::chrome::Wire, BrowserError};

/// Both ends of a connection: ours, and that of Chrome.
fn connected() -> (Wire, DuplexStream) {
    let (ours, theirs) = duplex(4_096);
    let (output, input) = split(ours);
    (Wire::new(output, input, |_| Vec::new()), theirs)
}

async fn next(chrome: &mut BufReader<DuplexStream>) -> Value {
    let mut text = Vec::new();
    chrome.read_until(0, &mut text).await.expect("it is open");
    serde_json::from_slice(&text[..text.len() - 1]).expect("it is JSON")
}

async fn say(chrome: &mut BufReader<DuplexStream>, what: Value) {
    let text = format!("{what}\0");
    chrome.write_all(text.as_bytes()).await.expect("it is open");
}

#[tokio::test]
async fn each_command_gets_its_own_answer() {
    let (wire, chrome) = connected();
    let mut chrome = BufReader::new(chrome);
    let answers = async {
        let (one, two) = (next(&mut chrome).await, next(&mut chrome).await);
        assert_eq!(one["sessionId"], "page");
        say(&mut chrome, json!({ "method": "Some.event", "params": {} })).await;
        say(
            &mut chrome,
            json!({ "id": two["id"], "error": { "message": "no" } }),
        )
        .await;
        say(
            &mut chrome,
            json!({ "id": one["id"], "result": { "a": 1 } }),
        )
        .await;
    };
    let (one, two, ()) = tokio::join!(
        wire.ask("One", json!({}), Some("page")),
        wire.ask("Two", json!({}), None),
        answers
    );
    assert_eq!(one, Ok(json!({ "a": 1 })));
    assert_eq!(two, Err(BrowserError::Failed("no".into())));
}

#[tokio::test(start_paused = true)]
async fn a_chrome_that_is_gone_or_hangs_is_an_error() {
    let (wire, chrome) = connected();
    let hangs = wire.ask("One", json!({}), None).await;
    assert!(matches!(hangs, Err(BrowserError::Failed(why)) if why.contains("does not answer")));
    drop(chrome);
    assert_eq!(
        wire.ask("Two", json!({}), None).await,
        Err(BrowserError::NoPage)
    );
}

#[tokio::test]
async fn a_page_that_is_closed_is_noticed_while_chrome_goes_on() {
    let (wire, chrome) = connected();
    let mut chrome = BufReader::new(chrome);
    let closes = async {
        next(&mut chrome).await;
        let other =
            json!({ "method": "Target.detachedFromTarget", "params": { "sessionId": "other" } });
        say(&mut chrome, other).await;
        let ours =
            json!({ "method": "Target.detachedFromTarget", "params": { "sessionId": "page" } });
        say(&mut chrome, ours).await;
    };
    let (waited, ()) = tokio::join!(wire.ask("One", json!({}), Some("page")), closes);
    assert_eq!(waited, Err(BrowserError::NoPage));
    let refuses = async {
        let two = next(&mut chrome).await;
        let why = json!({ "code": -32_001, "message": "Session with given id not found." });
        say(&mut chrome, json!({ "id": two["id"], "error": why })).await;
    };
    let (asked, ()) = tokio::join!(wire.ask("Two", json!({}), Some("page")), refuses);
    assert_eq!(asked, Err(BrowserError::NoPage));
}
