//! The user goes back to the end of a milestone.

use super::*;
use crate::{front_door::SettleError, protocol::PointId, tools::Decisions};

async fn point(bench: &Bench, milestone: usize) -> PointId {
    let DoneStep { point, .. } = plan(bench).await.done[milestone - 1];
    point.expect("every milestone has one")
}

async fn go_back(bench: &Bench, point: PointId) -> Result<(), SettleError> {
    bench.core.go_back(CHAT, point, &Decisions::new()).await
}

#[tokio::test]
async fn the_user_goes_back_to_the_end_of_a_milestone() {
    let bench = bench(vec![
        write("one", "one two"),
        done(1),
        Turn::Say(DONE),
        write("two", "two three"),
        done(2),
        Turn::Say(DONE),
        waits(3),
        Turn::Say("Shall I?"),
        waits(2),
        Turn::Say("I see."),
    ]);
    bench.run(start("plans/words")).await;
    let (first, second) = (point(&bench, 1).await, point(&bench, 2).await);
    go_back(&bench, first)
        .await
        .expect("nobody else changed a file");
    assert_eq!(bench.text("a.txt").as_deref(), Some("one two\n"));
    assert_eq!(plan(&bench).await.done.len(), 1);
    for gone in [first, second] {
        assert_eq!(go_back(&bench, gone).await, Err(SettleError::NothingOpen));
    }

    bench.run(request("take another way")).await;
    let told = told(&bench);
    let again = &told[8];
    for part in [
        "Step 2 of 3",
        "went back to the end of an earlier milestone",
        "take another way",
    ] {
        assert!(again.contains(part), "{part}: {again}");
    }
    assert!(!again.contains("Report number 2."), "{again}");
    let undone = bench.core.undo_changes(CHAT, &Decisions::new()).await;
    undone.expect("all of the plan can still be undone");
    assert_eq!(bench.text("a.txt").as_deref(), Some("one\n"));
}

/// Otherwise the next message would forget the points.
#[tokio::test]
async fn the_changes_stay_open_until_the_plan_is_built() {
    let turns = vec![
        waits(1),
        Turn::Say("Which word?"),
        waits(1),
        Turn::Say("ok"),
    ];
    let bench = bench(turns);
    bench.run(start("plans/words")).await;
    bench.run(request("go on")).await;
    let changes = bench.core.open_changes(CHAT).await.expect("no run works");
    assert!(changes.is_some_and(|changes| !changes.run_finished));
}
