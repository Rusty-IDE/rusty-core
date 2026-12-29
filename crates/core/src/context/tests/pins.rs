//! Pinned messages are always there.

use super::support::{calls, long, result, says, texts, user, Talk, CHAT};
use crate::{
    context::conversation::{undone, ConversationStore, Pin},
    protocol::{CompactionMethod, ContextError, EntryNumber, Reason},
    test_support::fake_model,
};

/// Entry 2 says "old answer", 4 is a call and its text, 5 its result. The rest is long.
async fn long_talk() -> Talk {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add_all([user("first"), says("old answer"), user("old question")])
        .await;
    talk.add_all([calls(&["a"]), result("a", "old result", vec![])])
        .await;
    for number in 0..12 {
        talk.add(says(&long(&format!("n{number}"), 5_000))).await;
    }
    talk
}

#[tokio::test]
async fn a_pinned_message_stays_when_the_chat_is_summarised() {
    let mut talk = long_talk().await;
    talk.pin(2).await;
    let built = talk.next().await;
    let report = built.compaction.as_ref().expect("it was too long");
    assert_eq!(report.method, CompactionMethod::Summary);
    let seen = texts(&built);
    assert_eq!(seen[0], "user: first");
    assert!(seen[1].starts_with("summary: a summary"));
    assert_eq!(seen[2..4], ["agent: old answer", "user: old question"]);
    assert!(seen[4].starts_with("agent: n"));
    // The first request, the latest one before the newest part, and the pin.
    assert_eq!(report.kept, 3);
}

#[tokio::test]
async fn a_message_pinned_after_it_was_summarised_comes_back() {
    let mut talk = long_talk().await;
    assert!(!texts(&talk.next().await).contains(&"agent: old answer".into()));
    talk.pin(2).await;
    assert!(texts(&talk.next().await).contains(&"agent: old answer".into()));
    let unpinned = talk.store.set_pin(CHAT, EntryNumber(2), Pin::NotPinned);
    unpinned.await.expect("memory works");
    assert!(!texts(&talk.next().await).contains(&"agent: old answer".into()));
}

#[tokio::test]
async fn a_pinned_tool_result_is_shown_without_its_call() {
    let mut talk = long_talk().await;
    talk.pin(4).await;
    talk.pin(5).await;
    let seen = texts(&talk.next().await);
    let pinned = "note: The user pinned this result of a tool:\nold result";
    assert!(seen.contains(&pinned.into()));
    assert!(!seen.iter().any(|text| text == "agent: a"));
}

#[tokio::test]
async fn a_pinned_result_is_not_cut() {
    let mut talk = Talk::new(10_000, fake_model::fails()).await;
    let big = long("big", 9_000);
    talk.add_all([user("go"), calls(&["a", "b"]), result("a", &big, vec![])])
        .await;
    talk.add(result("b", &long("other", 30_000), vec![])).await;
    talk.pin(3).await;
    let seen = texts(&talk.next().await);
    assert_eq!(seen[2], format!("a: {big}"));
    assert!(seen[3].contains("characters left out"));
}

#[tokio::test]
async fn a_pinned_message_of_undone_work_stays() {
    let mut talk = Talk::new(100_000, fake_model::fails()).await;
    talk.add_all([
        user("first"),
        says("ok"),
        user("again"),
        says("keep me"),
        says("not me"),
    ])
    .await;
    let entry = undone(
        &talk.saved().await,
        EntryNumber(3),
        Reason::new("it failed"),
        Vec::new(),
    );
    talk.add(entry).await;
    talk.pin(4).await;
    let seen = texts(&talk.next().await);
    assert_eq!(seen[..3], ["user: first", "agent: ok", "agent: keep me"]);
    assert_eq!(seen.len(), 4);
}

#[tokio::test]
async fn too_many_pins_end_the_run_and_say_so() {
    let mut talk = Talk::new(10_000, fake_model::says("a summary")).await;
    talk.add_all([user("go"), says(&long("big", 60_000)), says("ok")])
        .await;
    talk.pin(2).await;
    let error = talk
        .try_next()
        .await
        .expect_err("the pin alone is too long");
    assert_eq!(error, ContextError::DoesNotFit);
    assert!(error.to_string().contains("Remove some pins"));
}
