//! Work that was undone.

use super::support::{calls, long, result, says, texts, user, Talk};
use crate::{
    context::conversation::undone,
    protocol::{EntryNumber, Fact, Reason},
    test_support::fake_model,
};

fn ran(command: &str) -> Fact {
    Fact::CommandRan {
        command: command.into(),
        exit: Some(0),
    }
}

async fn undo_from(talk: &mut Talk, first: u64) {
    let entries = talk.saved().await;
    let why = Reason::new("the model could not be reached");
    talk.add(undone(&entries, EntryNumber(first), why, Vec::new()))
        .await;
}

#[tokio::test]
async fn the_model_reads_a_note_and_not_the_undone_work() {
    let mut talk = Talk::new(100_000, fake_model::fails()).await;
    talk.add_all([
        user("first"),
        calls(&["a"]),
        result("a", "", vec![ran("cargo test")]),
    ])
    .await;
    talk.add_all([
        user("second"),
        calls(&["b"]),
        result("b", "", vec![ran("npm publish")]),
    ])
    .await;
    undo_from(&mut talk, 4).await;
    talk.add(user("third")).await;
    let seen = texts(&talk.next().await);
    assert_eq!(seen.len(), 5);
    assert_eq!(seen[..3], ["user: first", "agent: a", "a: "]);
    assert!(seen[3].contains("the model could not be reached"));
    assert!(seen[3].ends_with("\n- npm publish"));
    assert!(!seen[3].contains("cargo test"));
    assert_eq!(seen[4], "user: third");
    assert_eq!(talk.saved().await.len(), 8);
}

#[tokio::test]
async fn an_undone_first_request_is_not_the_first_request() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add_all([user("bad"), says("tried")]).await;
    undo_from(&mut talk, 1).await;
    talk.add(user("good")).await;
    talk.add_all((0..12).map(|_| says(&long("n", 5_000)))).await;
    let seen = texts(&talk.next().await);
    assert_eq!(seen[0], "user: good");
    assert!(!seen.contains(&"user: bad".into()));
    let asked = &talk.summariser.questions()[0];
    assert!(!asked.contains("tried"));
    assert!(asked.contains("the user undid it"));
}

#[tokio::test]
async fn the_summary_from_before_counts_again() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    talk.add(user("first")).await;
    talk.add_all((0..12).map(|number| says(&long(&format!("n{number}"), 5_000))))
        .await;
    let before = texts(&talk.next().await);
    talk.add(user("second")).await;
    talk.add_all((0..12).map(|number| says(&long(&format!("m{number}"), 5_000))))
        .await;
    assert!(talk.next().await.compaction.is_some());
    undo_from(&mut talk, 14).await;
    talk.reopen().await;
    let built = talk.next().await;
    assert!(built.compaction.is_none());
    let seen = texts(&built);
    assert_eq!(seen[..before.len()], before);
    assert_eq!(seen.len(), before.len() + 1);
}
