//! Making a conversation smaller.

use super::support::{calls, long, read, result, says, says_after, texts, user, Talk, CHAT};
use crate::{
    context::conversation::ConversationStore,
    protocol::{
        CompactionMethod, ContextError, ConversationContext, Entry, Fact, FilePart, InputRequest,
        LiveEvent, ReplySettings, StopReason, TaskItem, TaskState, Tokens, UserMessage, WaitingFor,
    },
    test_support::{fake_model, watched_run_scope},
};

/// So many replies that they do not fit.
async fn fill(talk: &mut Talk) {
    talk.add_all((0..12).map(|number| says(&long(&format!("n{number}"), 5_000))))
        .await;
}

/// Reads the same file twice.
async fn read_twice(talk: &mut Talk, first: FilePart, second: FilePart) -> Vec<String> {
    talk.add_all([user("go"), calls(&["a"])]).await;
    talk.add(result("a", &long("one", 30_000), vec![read("a.rs", first)]))
        .await;
    talk.add(calls(&["b"])).await;
    talk.add(result(
        "b",
        &long("two", 30_000),
        vec![read("a.rs", second)],
    ))
    .await;
    texts(&talk.next().await)
}

#[tokio::test]
async fn old_copies_go_first_and_no_model_is_asked() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    let lines = FilePart::Lines { from: 1, to: 9 };
    let seen = read_twice(&mut talk, lines, FilePart::Whole).await;
    assert_eq!(seen[2], "a: Left out, because a.rs was read again later.");
    assert!(seen[4].starts_with("b: two xxx"));
    assert!(talk.summariser.questions().is_empty());
    let made = talk
        .store
        .load(CHAT)
        .await
        .expect("memory works")
        .compactions;
    assert!(made[0].summary.is_none());
}

#[tokio::test]
async fn a_copy_that_holds_more_than_the_later_one_stays() {
    let mut talk = Talk::new(20_000, fake_model::fails()).await;
    let (some, more) = (
        FilePart::Lines { from: 1, to: 9 },
        FilePart::Lines { from: 1, to: 10 },
    );
    assert!(read_twice(&mut talk, more, some).await[2].starts_with("a: one"));
}

#[tokio::test]
async fn a_result_that_did_more_than_read_is_no_copy() {
    let mut talk = Talk::new(20_000, fake_model::fails()).await;
    let ran = Fact::CommandRan {
        command: "ls".into(),
        exit: Some(0),
    };
    let whole = || read("a.rs", FilePart::Whole);
    talk.add_all([user("go"), calls(&["a", "b", "c"])]).await;
    talk.add(result("a", &long("one", 30_000), vec![whole(), ran]))
        .await;
    talk.add(result(
        "b",
        &long("two", 30_000),
        vec![whole(), read("b.rs", FilePart::Whole)],
    ))
    .await;
    talk.add(result("c", "three", vec![whole()])).await;
    let seen = texts(&talk.next().await);
    assert!(seen[2].starts_with("a: one") && seen[3].starts_with("b: two"));
}

#[tokio::test]
async fn a_summary_stands_between_the_first_request_and_the_newest_part() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    let tasks = vec![TaskItem {
        text: "write it".into(),
        state: TaskState::Started,
    }];
    talk.add_all([
        calls(&["a"]),
        result("a", "", vec![Fact::TasksSet { tasks }]),
    ])
    .await;
    fill(&mut talk).await;
    let built = talk.next().await;
    let seen = texts(&built);
    assert_eq!(seen[0], "user: first");
    assert!(
        seen[1].starts_with("summary: a summary\n\nTask list at that time:\n- [started] write it")
    );
    assert!(seen[2..].iter().all(|text| text.starts_with("agent: n")));
    assert!(seen.len() >= 8);
    assert!(built.report.total.0 <= 20_000 * 60 / 100);
    let report = built.compaction.expect("it was shortened");
    assert_eq!(report.after, built.report.total);
    assert_eq!(report.entries, 15 - (seen.len() - 1));
}

#[tokio::test]
async fn the_next_input_is_the_same_and_not_shortened_again() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    let one = talk.next().await;
    let other = talk.next().await;
    assert_eq!(one.input, other.input);
    assert!(other.compaction.is_none());
    talk.reopen().await;
    assert_eq!(talk.next().await.input, one.input);
}

#[tokio::test]
async fn a_second_summary_builds_on_the_first() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    talk.next().await;
    fill(&mut talk).await;
    talk.next().await;
    let asked = talk.summariser.questions();
    assert_eq!(asked.len(), 2);
    assert!(asked[0].contains("User: first") && asked[0].contains("Agent: n0"));
    assert!(asked[1].starts_with("Earlier summary:\na summary"));
    assert!(!asked[1].contains("User: first"));
}

#[tokio::test]
async fn without_a_summary_older_entries_are_left_out() {
    for summariser in [
        fake_model::fails(),
        fake_model::says("  "),
        fake_model::ends_with("half", StopReason::OutputLimit),
    ] {
        let mut talk = Talk::new(20_000, summariser).await;
        talk.add(user("first")).await;
        fill(&mut talk).await;
        let built = talk.next().await;
        let report = built.compaction.as_ref().expect("it was shortened");
        assert_eq!(report.method, CompactionMethod::LeftOut);
        assert!(texts(&built)[1].contains("was left out"));
    }
}

#[tokio::test]
async fn the_newest_part_never_begins_with_a_result() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    talk.add(calls(&names)).await;
    talk.add_all(
        names
            .iter()
            .map(|name| result(name, &long("r", 3_000), vec![])),
    )
    .await;
    let seen = texts(&talk.next().await);
    let place = seen
        .iter()
        .position(|text| text == "agent: a,b,c,d,e,f,g,h");
    let place = place.expect("the call stays with its results");
    assert!(seen[place + 1].starts_with("a: r"));
    assert_eq!(seen.len(), place + 9);
}

#[tokio::test]
async fn long_output_is_cut_when_a_summary_is_not_enough() {
    let mut talk = Talk::new(10_000, fake_model::says("a summary")).await;
    talk.add_all([user("go"), calls(&["a"])]).await;
    let output = format!("begin{}end", "x".repeat(90_000));
    talk.add(result("a", &output, vec![])).await;
    let seen = texts(&talk.next().await);
    assert!(seen[2].starts_with("a: begin") && seen[2].ends_with("end"));
    assert!(seen[2].contains("86008 characters left out"));
}

#[tokio::test]
async fn an_input_that_cannot_be_made_smaller_is_an_error() {
    let mut talk = Talk::new(300, fake_model::says("a summary")).await;
    talk.add(user("go")).await;
    assert_eq!(talk.try_next().await, Err(ContextError::DoesNotFit));
}

#[tokio::test]
async fn the_user_sees_that_the_run_waits_but_not_the_summary() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    let (scope, mut live) = watched_run_scope();
    let request = InputRequest {
        model: &crate::test_support::model(),
        info: &talk.info.clone(),
        too_long: None,
        tools: &[],
        settings: ReplySettings::default(),
    };
    talk.chat
        .next_input(request.clone(), &scope)
        .await
        .expect("it fits");
    assert_eq!(
        live.try_recv(),
        Ok(LiveEvent::Waiting(WaitingFor::Compaction))
    );
    assert_eq!(live.try_recv(), Ok(LiveEvent::WaitOver));
    assert!(live.try_recv().is_err());
    talk.chat
        .record(Entry::User(UserMessage { parts: vec![] }))
        .await
        .expect("memory works");
    scope.cancel.cancel();
    fill(&mut talk).await;
    let stopped = talk.chat.next_input(request, &scope).await;
    assert_eq!(stopped, Err(ContextError::Cancelled));
}

/// Both read parts of one file. Whether the first result was left out.
async fn is_old_copy(first: (u32, u32), second: (u32, u32)) -> bool {
    let mut talk = Talk::new(20_000, fake_model::fails()).await;
    let lines = |(from, to)| FilePart::Lines { from, to };
    let seen = read_twice(&mut talk, lines(first), lines(second)).await;
    seen[2].contains("read again later")
}

#[tokio::test]
async fn a_copy_is_old_only_when_every_line_was_read_again() {
    assert!(is_old_copy((2, 8), (2, 8)).await);
    assert!(is_old_copy((3, 7), (2, 8)).await);
    assert!(!is_old_copy((1, 7), (2, 8)).await);
    assert!(!is_old_copy((3, 9), (2, 8)).await);
    let mut talk = Talk::new(20_000, fake_model::fails()).await;
    let lines = FilePart::Lines { from: 1, to: 9 };
    let seen = read_twice(&mut talk, FilePart::Whole, lines).await;
    assert!(seen[2].starts_with("a: one"));
}

#[tokio::test]
async fn only_what_was_there_is_cut_and_a_request_less_than_a_result() {
    let mut talk = Talk::new(10_000, fake_model::fails()).await;
    talk.add_all([user(&long("go", 6_000)), calls(&["a"])])
        .await;
    talk.add(result("a", &long("one", 60_000), vec![])).await;
    talk.next().await;
    talk.add_all([calls(&["b"]), result("b", &long("two", 6_000), vec![])])
        .await;
    let seen = texts(&talk.next().await);
    assert!(!seen[0].contains("left out") && seen[2].contains("left out"));
    assert!(!seen[4].contains("left out"));
}

#[tokio::test]
async fn a_size_from_before_the_shortening_does_not_count() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    talk.add(says_after("ok", 18_000)).await;
    let built = talk.next().await;
    assert!(built.report.total.0 < 12_000);
    assert!(talk.next().await.compaction.is_none());
}

#[tokio::test]
async fn that_something_was_left_out_is_said_once_and_the_summary_stays() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    talk.next().await;
    talk.summariser = fake_model::fails();
    talk.reopen().await;
    for _ in 0..2 {
        fill(&mut talk).await;
        let summary = &texts(&talk.next().await)[1];
        assert!(summary.starts_with("summary: a summary"));
        assert_eq!(summary.matches("was left out").count(), 1);
    }
}

#[tokio::test]
async fn a_long_part_is_cut_to_fit_the_model_that_summarises() {
    let mut talk = Talk::new(400_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    talk.add_all((0..200).map(|_| says(&long("n", 7_000))))
        .await;
    assert!(talk.next().await.compaction.is_some());
    let asked = &talk.summariser.questions()[0];
    assert!(asked.len() < 262_500 && asked.contains("characters left out"));
}

#[tokio::test]
async fn nothing_is_saved_or_asked_when_it_cannot_get_smaller() {
    let mut talk = Talk::new(10_000, fake_model::says("a summary")).await;
    talk.add_all([user("go"), says(&long("n", 28_000))]).await;
    for _ in 0..2 {
        assert!(talk.next().await.compaction.is_none());
    }
    assert!(talk.summariser.questions().is_empty());
    let stored = talk.store.load(CHAT).await.expect("memory works");
    assert!(stored.compactions.is_empty());
}

#[tokio::test]
async fn the_same_part_is_not_summarised_twice() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    fill(&mut talk).await;
    talk.next().await;
    talk.info.context_window = Tokens(11_000);
    talk.next().await;
    assert_eq!(talk.summariser.questions().len(), 1);
}
