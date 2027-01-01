//! How the page looks while it is used.

use serde_json::{json, Value};

use crate::{
    protocol::PageView,
    tools::browser::chrome::{Happened, Live},
};

fn happened(event: &str, about: Value) -> Happened {
    Happened {
        event: event.into(),
        about,
        session: Some("page".into()),
    }
}

#[tokio::test]
async fn only_the_newest_frame_is_kept_and_each_is_confirmed() {
    let (live, frames) = Live::new();
    let mut view = PageView::new(frames);
    for (number, data) in [(1, "AAAA"), (2, "BBBB")] {
        let size = json!({ "deviceWidth": 900, "deviceHeight": 700.4 });
        let about = json!({ "data": data, "metadata": size, "sessionId": number });
        let reaction = live.take(happened("Page.screencastFrame", about));
        let reaction = reaction.expect("it is a frame");
        assert_eq!(reaction.command, "Page.screencastFrameAck");
        assert_eq!(reaction.with, json!({ "sessionId": number }));
        assert_eq!(reaction.session.as_deref(), Some("page"));
    }
    let frame = view.next().await.expect("there is one");
    assert_eq!(
        (frame.width, frame.height, frame.data.base64()),
        (900, 700, "BBBB")
    );
    let other = live.take(happened("Page.windowOpen", json!({})));
    assert!(other.is_err());
    drop(live);
    assert_eq!(view.next().await, None);
}
