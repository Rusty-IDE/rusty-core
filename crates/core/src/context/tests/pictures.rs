//! Which pictures the model sees again.

use super::support::{calls, long, result, says, user, Talk};
use crate::{
    protocol::{BuiltInput, Entry, Fact, HistoryItem},
    test_support::{fake_browser::picture, fake_model},
};

fn taken() -> Vec<Fact> {
    vec![Fact::PictureTaken(picture(750, 1_000))]
}

/// For each result with the text "photo", whether its picture is there.
fn seen(built: &BuiltInput) -> Vec<bool> {
    let results = built.input.history.iter().filter_map(|item| match item {
        HistoryItem::Entry(Entry::ToolResult { outcome, .. }) => {
            Some(outcome.pictures().next().is_some())
        }
        HistoryItem::Entry(_) | HistoryItem::Summary(_) => None,
    });
    results.collect()
}

async fn talk_with(pictures: usize) -> Talk {
    let mut talk = Talk::new(100_000, fake_model::says("summary")).await;
    talk.add(user("go")).await;
    for call in 0..pictures {
        let call = call.to_string();
        talk.add_all([calls(&[&call]), result(&call, "photo", taken())])
            .await;
    }
    talk
}

#[tokio::test]
async fn only_the_newest_pictures_are_seen_and_three_go_at_once() {
    for (taken, left) in [(4, 4), (5, 2), (6, 3), (7, 4), (8, 2)] {
        let seen = seen(&talk_with(taken).await.next().await);
        let expected: Vec<_> = (0..taken).map(|place| place >= taken - left).collect();
        assert_eq!(seen, expected, "{taken}");
    }
}

#[tokio::test]
async fn a_pinned_picture_stays() {
    let mut talk = talk_with(5).await;
    // The first result.
    talk.pin(3).await;
    assert_eq!(seen(&talk.next().await), [true; 5]);
    talk.add_all([calls(&["new"]), result("new", "photo", taken())])
        .await;
    let expected = [true, false, false, false, true, true];
    assert_eq!(seen(&talk.next().await), expected);
}

#[tokio::test]
async fn a_picture_counts_for_the_size() {
    let none = talk_with(0).await.next().await.report.total;
    let one = talk_with(1).await.next().await.report.total;
    assert!(one.0 > none.0 + 1_000, "{one:?}");
}

#[tokio::test]
async fn shortening_leaves_out_pictures_but_not_one_that_was_not_seen() {
    let mut talk = Talk::new(10_000, fake_model::says("summary")).await;
    talk.add_all([
        user("go"),
        calls(&["a"]),
        result("a", &long("old", 9_000), Vec::new()),
        calls(&["b"]),
        result("b", "photo", taken()),
        says("nice"),
        calls(&["c"]),
        result("c", &long("big", 20_000), taken()),
    ])
    .await;
    let built = talk.next().await;
    assert!(built.compaction.is_some());
    let all = seen(&built);
    assert_eq!(all.last(), Some(&true), "{all:?}");
    assert!(all.iter().rev().skip(1).all(|seen| !seen), "{all:?}");
}
