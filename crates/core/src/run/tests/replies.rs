//! What each kind of reply does.

use super::support::{bench, calls, ends_with, fails, says, Turn};
use crate::protocol::{
    Clock, Detail, ModelError, Reason, RunOutcome, StopReason, SystemClock, Tokens, TooLong,
};

fn cut_off(text: &str, names: &[&str]) -> Turn {
    ends_with(text, names, StopReason::OutputLimit)
}

fn too_long(limit: Option<u64>) -> Turn {
    let limit = limit.map(Tokens);
    fails(ModelError::WindowFull { limit })
}

async fn failure(turns: Vec<Turn>) -> String {
    let outcome = bench().run(turns).await.end.outcome;
    let RunOutcome::Failed(Reason(why)) = outcome else {
        panic!("it did not fail: {outcome:?}");
    };
    why
}

#[tokio::test(start_paused = true)]
async fn a_cut_off_reply_is_kept_and_continued() {
    let seen = bench()
        .run(vec![cut_off("One, ", &["edit"]), says("two.")])
        .await;
    assert_eq!(seen.end.answer, "One, two.");
    let told = seen.told();
    assert_eq!(told[0], "reply: One, edit");
    assert!(
        told[1].starts_with("c1: Not run, because the reply broke off"),
        "{told:?}"
    );
    assert!(
        told[2].starts_with("advice reply: Your reply was cut off"),
        "{told:?}"
    );
    assert_eq!(told.len(), 4);
}

#[tokio::test(start_paused = true)]
async fn an_empty_reply_is_asked_again_and_not_kept() {
    for stop in [
        StopReason::Finished,
        StopReason::OutputLimit,
        StopReason::ToolCalls,
    ] {
        let seen = bench()
            .run(vec![ends_with(" \n", &[], stop), says("Here.")])
            .await;
        assert_eq!(seen.told().len(), 2);
        assert!(seen.told()[0].starts_with("advice reply: Your reply was empty"));
        assert_eq!(seen.end.answer.trim(), "Here.");
    }
}

#[tokio::test(start_paused = true)]
async fn two_unusable_replies_in_a_row_fail() {
    let why = failure(vec![cut_off("a", &[]), says("")]).await;
    assert_eq!(why, "the model gave two unusable replies in a row");
    // A good one in between starts the count again.
    let turns = vec![
        cut_off("a", &[]),
        calls(&["edit"]),
        cut_off("b", &[]),
        says("c"),
    ];
    let seen = bench().run(turns).await;
    assert_eq!(seen.end.answer, "bc");
}

#[tokio::test(start_paused = true)]
async fn an_input_that_is_too_long_is_shortened_three_times() {
    let turns = vec![
        too_long(Some(9)),
        too_long(None),
        too_long(None),
        calls(&["edit"]),
        too_long(None),
        too_long(None),
        too_long(None),
        says("Done."),
    ];
    let seen = bench().run(turns).await;
    assert_eq!(seen.end.answer, "Done.");
    let known = TooLong {
        limit: Some(Tokens(9)),
    };
    let unknown = Some(TooLong { limit: None });
    let asked = [
        None,
        Some(known),
        unknown,
        unknown,
        None,
        unknown,
        unknown,
        unknown,
    ];
    let how: Vec<_> = seen.asked.into_iter().map(|(how, _)| how).collect();
    assert_eq!(how, asked);
    let turns = (0..4).map(|_| too_long(None)).collect();
    assert_eq!(failure(turns).await, "the input does not fit the model");
}

#[tokio::test(start_paused = true)]
async fn a_model_that_does_not_go_on_ends_the_run_with_the_reason() {
    let ends = |stop| ends_with("text", &["edit"], stop);
    let detail = Detail {
        text: "no such model".into(),
    };
    let table = [
        (ends(StopReason::Refused), "the model refused to answer"),
        (
            ends(StopReason::Other("odd".into())),
            "the model stopped for this reason: odd",
        ),
        (
            fails(ModelError::RateLimited { retry_after: None }),
            "too many requests",
        ),
        (
            fails(ModelError::BadRequest(detail)),
            "the request was not accepted: no such model",
        ),
    ];
    for (turn, why) in table {
        assert_eq!(failure(vec![turn]).await, why);
    }
    let seen = bench().run(vec![fails(ModelError::Cancelled)]).await;
    assert_eq!(seen.end.outcome, RunOutcome::Cancelled);
}

#[tokio::test(start_paused = true)]
async fn a_provider_that_is_used_up_ends_the_run_with_the_time() {
    let until = Some(SystemClock.now());
    let turns = vec![calls(&["edit"]), fails(ModelError::UsedUp { until })];
    let why = Reason::new("the limit of the provider is reached");
    let seen = bench().run(turns).await;
    assert_eq!(seen.end.outcome, RunOutcome::UsedUp { why, until });
}

#[tokio::test(start_paused = true)]
async fn calls_of_a_refused_reply_get_a_result() {
    let turn = ends_with("text", &["edit"], StopReason::Refused);
    let told = bench().run(vec![turn]).await.told();
    assert_eq!(told[0], "reply: textedit");
    assert!(told[1].starts_with("c1: Not run"), "{told:?}");
}
