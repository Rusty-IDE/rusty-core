//! The tools with the Chrome of this computer, without a window, and a small app.

use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::support::Bench;
use crate::tools::Chrome;

const APP: &str = include_str!("app.html");

/// Serves the app on a free port until the test ends.
pub async fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port is free");
    let address = listener.local_addr().expect("it has one");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = vec![0; 8_192];
                let size = stream.read(&mut request).await.unwrap_or_default();
                let request = String::from_utf8_lossy(&request[..size]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default();
                let (status, body) = match path {
                    "/" => ("200 OK", APP),
                    "/second" => ("200 OK", "<title>Two</title><h1>Second page</h1>"),
                    "/frame" => (
                        "200 OK",
                        "<button onclick=\"this.textContent = 'inner done'\">Inner</button>",
                    ),
                    "/away" => ("302 Found\r\nlocation: https://example.com/", ""),
                    _ => ("404 Not Found", "nothing"),
                };
                let answer = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(answer.as_bytes()).await.ok();
            });
        }
    });
    format!("http://{address}/")
}

async fn opened() -> (Bench, String, String) {
    let address = serve().await;
    let bench = Bench::new(Arc::new(Chrome::unseen().expect("Chrome is installed")));
    let page = json!({ "page": address, "width": 900, "dark": true });
    let text = bench.open(page).await;
    (bench, address, text)
}

#[tokio::test]
#[ignore = "needs Chrome"]
async fn real_page_is_used_like_by_a_user() {
    let (bench, _, text) = opened().await;
    for part in [
        "heading \"Sign in\"",
        "textbox \"Email\" = \"old\"",
        "button \"Continue\" (disabled)",
        "is dark",
        "900 wide",
        "button \"Inner\"",
    ] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
    let steps = json!([
        { "do": "type", "on": "textbox Email", "text": "me@b.c" },
        { "do": "press", "on": "textbox Email", "text": "Enter" },
        { "do": "expect", "text": "entered me@b.c" },
        { "do": "type", "on": "date Day", "text": "2027-01-02" },
        { "do": "click", "on": "checkbox Stay" },
        { "do": "expect", "on": "checkbox Stay", "is": "checked" },
        { "do": "choose", "on": "combobox Size", "text": "Large" },
        { "do": "expect", "on": "combobox Size", "text": "Large" },
        { "do": "click", "on": "button Inner" },
        { "do": "expect", "on": "button \"inner done\"" },
        { "do": "click", "on": "text Plain" },
        { "do": "expect", "text": "plain clicked" },
        { "do": "click", "on": "button Continue" },
        { "do": "expect", "text": "welcome me@b.c true" },
        { "do": "click", "on": "link Second" },
        { "do": "expect", "on": "heading \"Second page\"" },
    ]);
    let (problem, text) = bench.steps(json!({ "steps": steps })).await;
    assert_eq!(problem, None, "{text}");
    assert!(text.contains("/second (\"Two\")"), "{text}");
}

#[tokio::test]
#[ignore = "needs Chrome"]
async fn real_page_says_what_went_wrong() {
    let (bench, address, _) = opened().await;
    let step = |name: &str| json!({ "steps": [{ "do": "click", "on": name }] });
    let (_, text) = bench.steps(step("button Break")).await;
    for part in [
        "failed request: GET",
        "missing: 404",
        "error: Error: broken",
    ] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
    let (_, text) = bench.steps(step("button Under")).await;
    assert!(text.contains("<div#cover> lies over it"), "{text}");
    let (_, text) = bench.steps(step("button Continue")).await;
    assert!(text.contains("FAILED. It is disabled."), "{text}");
    let text = bench
        .look(json!({ "at": "element", "on": "heading \"Sign in\"" }))
        .await;
    assert!(text.contains("\ncolor: rgb(1, 2, 3)\n"), "{text}");
    let text = bench.look(json!({ "at": "console" })).await;
    assert!(text.contains("- console: hello 1"), "{text}");
    let closed = address.replace("http://", "http://localhost:1/?");
    let text = bench.open(json!({ "page": closed })).await;
    assert!(text.contains("could not be opened: net::ERR_"), "{text}");
}

#[tokio::test]
#[ignore = "needs Chrome, and shows a window for a moment"]
async fn real_window_that_the_user_sees_works_as_well() {
    let bench = Bench::new(Arc::new(Chrome::installed().expect("Chrome is installed")));
    let text = bench.open(json!({ "page": serve().await })).await;
    assert!(text.contains("1280 wide"), "{text}");
    let steps = json!([{ "do": "click", "on": "link Second" }, { "do": "expect", "on": "heading \"Second page\"" }]);
    let (problem, text) = bench.steps(json!({ "steps": steps })).await;
    assert_eq!(problem, None, "{text}");
    // Screens with finer pixels must not make it larger.
    let (told, real) = taken(&bench, json!({ "at": "picture" })).await;
    assert_eq!((told, real), ((1_280, 800), (1_280, 800)));
}

/// The size that is told of a picture, and the one in its bytes.
async fn taken(bench: &Bench, what: Value) -> ((u32, u32), (u32, u32)) {
    let (outcome, _) = bench.picture(what).await;
    let picture = outcome.pictures().next();
    let picture = picture.unwrap_or_else(|| panic!("no picture: {outcome:?}"));
    let bytes = STANDARD
        .decode(picture.data.base64())
        .expect("it is Base64");
    if let Ok(folder) = std::env::var("RUSTY_PICTURES") {
        let name = format!("{}x{}.jpg", picture.width, picture.height);
        std::fs::write(std::path::Path::new(&folder).join(name), &bytes).expect("it can be kept");
    }
    ((picture.width, picture.height), size_of_jpeg(&bytes))
}

/// The size is in the part that begins with one of the markers C0 to C2.
fn size_of_jpeg(bytes: &[u8]) -> (u32, u32) {
    let two = |at: usize| u32::from(bytes[at]) * 256 + u32::from(bytes[at + 1]);
    let mut at = 2;
    while !(0xC0..=0xC2).contains(&bytes[at + 1]) {
        at += 2 + two(at + 2) as usize;
    }
    (two(at + 7), two(at + 5))
}

#[tokio::test]
#[ignore = "needs Chrome"]
async fn real_picture_shows_the_page_or_one_thing() {
    let (bench, address, _) = opened().await;
    let close = |(told, real): ((u32, u32), (u32, u32))| {
        assert!(told.0.abs_diff(real.0) <= 1 && told.1.abs_diff(real.1) <= 1);
        told
    };
    let page = close(taken(&bench, json!({ "at": "picture" })).await);
    assert_eq!(page, (900, 800));
    let one = json!({ "at": "picture", "on": "heading \"Sign in\"" });
    let one = close(taken(&bench, one).await);
    assert!(one.1 < 300, "{one:?}");
    let inner = json!({ "at": "picture", "on": "button Inner" });
    let inner = close(taken(&bench, inner).await);
    assert!(inner.0 < 600 && inner.1 < 300, "{inner:?}");
    bench
        .open(json!({ "page": address, "width": 1_200, "height": 4_000 }))
        .await;
    let (width, height) = close(taken(&bench, json!({ "at": "picture" })).await);
    assert!(height <= 2_000 && width * height <= 1_610_000);
}

#[tokio::test]
#[ignore = "needs Chrome"]
async fn real_page_cannot_ask_or_lead_away() {
    let (bench, _, _) = opened().await;
    let step = |name: &str| json!({ "steps": [{ "do": "click", "on": name }] });
    let (_, text) = bench.steps(step("button Delete")).await;
    assert!(
        text.contains("got the answer no: Delete?") && text.contains("kept"),
        "{text}"
    );
    let yes = json!({ "say_yes": true, "steps": [{ "do": "click", "on": "button Delete" }, { "do": "expect", "text": "deleted" }] });
    let (problem, text) = bench.steps(yes).await;
    assert_eq!(problem, None, "{text}");
    let (_, text) = bench.steps(step("button Window")).await;
    assert!(
        text.contains("other in another window, which was closed"),
        "{text}"
    );
    let (_, text) = bench.steps(step("link Away")).await;
    assert!(
        text.contains("wanted to load https://example.com/, which was held back"),
        "{text}"
    );
}

#[tokio::test]
#[ignore = "needs Chrome"]
async fn real_browser_that_the_user_closed_is_opened_again() {
    let address = serve().await;
    let chrome = Arc::new(Chrome::unseen().expect("Chrome is installed"));
    let bench = Bench::new(chrome.clone());
    bench.open(json!({ "page": address })).await;
    chrome.close_page().await;
    let text = bench.open(json!({ "page": address })).await;
    assert!(text.contains("heading \"Sign in\""), "{text}");

    chrome.close_page().await;
    let steps = json!([{ "do": "expect", "text": "Sign in" }]);
    let (_, text) = bench.steps(json!({ "steps": steps })).await;
    assert!(text.contains("open_page"), "{text}");
    let text = bench.open(json!({ "page": address })).await;
    assert!(text.contains("heading \"Sign in\""), "{text}");
}
