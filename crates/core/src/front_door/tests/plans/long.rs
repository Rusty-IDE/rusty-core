//! What a plan needs because it takes hours: patience with the network, and a model for the reviews.

use super::*;
use crate::front_door::tests::support::named;

const LOOK: &str = "# Look\n## Around\nLook at it.\n";

fn written(text: &str) -> RecipeBuilder {
    let name = WorkflowName("plans/look".into());
    let text = text.into();
    request("build it").workflow(WorkflowChoice::StartText { name, text })
}

#[tokio::test(start_paused = true)]
async fn a_plan_survives_a_network_that_is_gone_for_long() {
    let gone = || (0..20).map(|_| Turn::Offline);
    let mut turns: Vec<_> = gone().collect();
    turns.push(done(1));
    // Its reviewer waits, too. A review that gave up would let the milestone pass.
    turns.extend(gone());
    turns.extend([Turn::Say(DONE), Turn::Say("built")]);
    let bench = bench(turns);
    let events = bench.run(written(LOOK)).await;
    assert_eq!(events.last(), Some(&completed(&[])));
    let review = plan(&bench).await.done[0].review.clone();
    assert_eq!(
        review.as_deref(),
        Some("It is there, and a.txt is the place.")
    );
}

#[tokio::test(start_paused = true)]
async fn other_work_soon_tells_the_user() {
    let bench = bench(vec![Turn::Offline, Turn::Offline, Turn::Offline]);
    let events = bench.run(request("hi")).await;
    let failed = events.last();
    assert!(
        matches!(failed, Some(RunEvent::Finished(RunOutcome::Failed(why))) if why.0.contains("no network")),
        "{failed:?}"
    );
}

/// Who was asked, in order.
async fn asked_with(reviewer: &str) -> Vec<String> {
    let bench = bench(vec![done(1), Turn::Say(DONE), Turn::Say("built")]);
    let recipe = written(LOOK).reviewer(named("test", reviewer));
    let events = bench.run(recipe).await;
    assert_eq!(events.last(), Some(&completed(&[])));
    let done = plan(&bench).await.done;
    assert!(done[0].review.is_some() && done[0].ended.is_some());
    let asked = bench.script.asked.lock().expect("no crash holds it");
    asked.clone()
}

#[tokio::test]
async fn another_model_reviews_when_the_user_wants_it() {
    let builder = crate::test_support::model().model.0;
    assert_eq!(asked_with("small").await, [&*builder, "small", &*builder]);
    // One that cannot be used is no reason to go on without a review.
    assert_eq!(asked_with("broken").await, [&*builder; 3]);
}
