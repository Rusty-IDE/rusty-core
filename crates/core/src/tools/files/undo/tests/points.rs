//! Going back to the middle of an attempt.

use std::{collections::BTreeMap, fs};

use super::support::{bench, create, delete, replace, Bench};
use crate::{
    protocol::PointId,
    test_support::path,
    tools::{ChoiceError, Decision, Settled},
};

async fn back(
    bench: &Bench,
    point: PointId,
    decided: &[(&str, Decision)],
) -> Result<Option<Settled>, ChoiceError> {
    let decided = decided.iter().map(|(name, what)| (path(name), *what));
    bench.attempt.put_back_to(point, &decided.collect()).await
}

#[tokio::test]
async fn files_are_as_they_were_at_the_point_and_the_rest_can_still_be_undone() {
    let mut bench = bench(&[("a", "1"), ("b", "1"), ("c", "1"), ("d", "1")]);
    bench
        .tool(&[replace("a", "1", "2"), delete("c", "1"), create("new", "2")])
        .await;
    let point = bench.attempt.take_point().await.expect("there is room");
    let folder = bench.folder.path().to_owned();
    let work = move || {
        for (name, text) in [("a", "3"), ("b", "3"), ("c", "3"), ("later", "3")] {
            fs::write(folder.join(name), text).expect("the folder is ours");
        }
        fs::remove_file(folder.join("new")).expect("it is there");
    };
    bench.command(work).await;
    bench.attempt.finish().expect("it can be written");
    bench.reopen();

    let since = bench.attempt.changed_since(point).await;
    let since = since.expect("it can be read").expect("it is there");
    let since: Vec<_> = since.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(since, ["a", "b", "c", "later", "new"]);

    back(&bench, point, &[])
        .await
        .expect("nobody else changed one");
    let texts = |names: [&str; 6]| names.map(|name| bench.text(name));
    let two = Some("2".to_owned());
    let one = Some("1".to_owned());
    let now = texts(["a", "b", "c", "d", "new", "later"]);
    assert_eq!(
        now,
        [two.clone(), one.clone(), None, one.clone(), two, None]
    );
    assert!(!bench.attempt.is_finished(), "the work goes on");

    // What comes next belongs to the attempt again, and all of it can be undone.
    bench.tool(&[replace("a", "2", "4")]).await;
    bench.put_back().await.expect("nobody else changed one");
    let now = texts(["a", "b", "c", "d", "new", "later"]);
    assert_eq!(
        now,
        [one.clone(), one.clone(), one.clone(), one, None, None]
    );
}

#[tokio::test]
async fn what_somebody_else_changed_since_needs_a_decision() {
    let bench = bench(&[("a", "1")]);
    bench.tool(&[replace("a", "1", "2")]).await;
    let point = bench.attempt.take_point().await.expect("there is room");
    bench.tool(&[replace("a", "2", "3")]).await;
    fs::write(bench.folder.path().join("a"), "mine").expect("the folder is ours");
    let asked = back(&bench, point, &[]).await;
    assert_eq!(asked, Err(ChoiceError::NotDecided(vec![path("a")])));
    assert_eq!(bench.text("a").as_deref(), Some("mine"));
    let decided = back(&bench, point, &[("a", Decision::Overwrite)]).await;
    decided.expect("it is decided");
    assert_eq!(bench.text("a").as_deref(), Some("2"));
    // It is as the attempt left it now, so nobody is asked again.
    bench.put_back().await.expect("nobody else changed one");
    assert_eq!(bench.text("a").as_deref(), Some("1"));
}

#[tokio::test]
async fn a_point_that_is_gone_changes_nothing() {
    let bench = bench(&[("a", "1")]);
    bench.tool(&[replace("a", "1", "2")]).await;
    let point = PointId(uuid::Uuid::new_v4());
    let gone = bench.attempt.put_back_to(point, &BTreeMap::new()).await;
    assert_eq!(gone, Ok(None));
    assert_eq!(bench.attempt.changed_since(point).await, Ok(None));
    assert_eq!(bench.text("a").as_deref(), Some("2"));
}
