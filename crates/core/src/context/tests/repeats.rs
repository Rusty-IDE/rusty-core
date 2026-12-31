//! What the model reads when a tool says the same again.

use super::support::{calls, long, read, result, says, texts, user, Talk};
use crate::{
    protocol::{Entry, Fact, FilePart},
    test_support::fake_model,
};

/// A file as `read_file` shows it.
fn file(version: &str, lines: &[String]) -> String {
    let count = lines.len();
    format!(
        "File: a.rs ({count} lines, version {version})\n[lines 1-{count}]\n{}",
        lines.join("\n")
    )
}

fn numbered(count: usize) -> Vec<String> {
    (1..=count)
        .map(|line| format!("this is line {line}"))
        .collect()
}

/// What the model sees of these results, one after the other.
async fn seen(results: Vec<(String, Vec<Fact>)>) -> Vec<String> {
    let mut talk = Talk::new(100_000, fake_model::fails()).await;
    talk.add(user("go")).await;
    for (number, (text, facts)) in results.into_iter().enumerate() {
        let call = number.to_string();
        talk.add_all([calls(&[&call]), result(&call, &text, facts)])
            .await;
    }
    let all = texts(&talk.next().await).into_iter().skip(2).step_by(2);
    all.map(|text| text.split_once(": ").expect("a result").1.to_owned())
        .collect()
}

fn whole() -> Vec<Fact> {
    vec![read("a.rs", FilePart::Whole)]
}

#[tokio::test]
async fn the_same_result_is_shown_once_and_again_when_the_model_insists() {
    let text = format!("Exit code 0.\n{}", long("same", 2_000));
    let seen = seen(vec![(text.clone(), Vec::new()); 4]).await;
    assert_eq!(seen[0], text);
    assert!(seen[1].starts_with("Exit code 0.\n[This is word for word the same"));
    assert_eq!(seen[2], text);
    assert!(seen[3].len() < 300);
}

#[tokio::test]
async fn short_results_are_repeated() {
    let seen = seen(vec![("ok".into(), Vec::new()); 2]).await;
    assert_eq!(seen, ["ok", "ok"]);
}

#[tokio::test]
async fn only_the_changed_lines_of_a_file_are_shown() {
    let before = numbered(100);
    let mut changed = before.clone();
    changed[49] = "another line".into();
    changed.insert(50, "a new line".into());
    let mut removed = changed.clone();
    removed.drain(9..12);
    let all = [("1", &before), ("2", &changed), ("3", &removed)];
    let results = all.map(|(version, lines)| (file(version, lines), whole()));
    let seen = seen(results.into()).await;
    assert_eq!(
        seen[1],
        "File: a.rs (101 lines, version 2)\n[All of the file is shown earlier in this conversation. Since then only this \
         changed: lines 50-50 are different.]\nNow this is there:\n[lines 50-51]\nanother line\na new line"
    );
    // It is told from the whole copy, and not from the last changes.
    assert!(seen[2].contains("lines 10-50 are different"), "{}", seen[2]);
    assert!(seen[2].ends_with("this is line 49\nanother line\na new line"));
}

#[tokio::test]
async fn lines_that_are_gone_or_new_are_told() {
    let before = numbered(100);
    let shorter = numbered(98);
    let longer = numbered(101);
    let gone = seen(vec![
        (file("1", &before), whole()),
        (file("2", &shorter), whole()),
    ])
    .await;
    assert!(gone[1].ends_with("lines 99-100 are different.]\nThey are gone now."));
    let new = seen(vec![
        (file("1", &before), whole()),
        (file("2", &longer), whole()),
    ])
    .await;
    let end =
        "after line 100, lines were added.]\nNow this is there:\n[lines 101-101]\nthis is line 101";
    assert!(new[1].ends_with(end), "{}", new[1]);
}

#[tokio::test]
async fn a_file_that_is_mostly_new_or_was_read_in_part_is_shown_whole() {
    let other: Vec<_> = numbered(100)
        .iter()
        .map(|line| format!("new {line}"))
        .collect();
    let (before, after) = (file("1", &numbered(100)), file("2", &other));
    let seen_new = seen(vec![(before.clone(), whole()), (after.clone(), whole())]).await;
    assert_eq!(seen_new[1], after);
    let part = vec![read("a.rs", FilePart::Lines { from: 1, to: 9 })];
    let seen_part = seen(vec![(before, part), (after.clone(), whole())]).await;
    assert_eq!(seen_part[1], after);
}

#[tokio::test]
async fn what_a_summary_took_away_is_shown_again() {
    let mut talk = Talk::new(20_000, fake_model::says("a summary")).await;
    let text = long("same", 3_000);
    talk.add_all([user("go"), calls(&["a"]), result("a", &text, Vec::new())])
        .await;
    talk.add_all((0..12).map(|number| says(&long(&format!("n{number}"), 5_000))))
        .await;
    talk.add_all([calls(&["b"]), result("b", &text, Vec::new())])
        .await;
    let seen = texts(&talk.next().await);
    assert!(!seen.contains(&format!("a: {text}")));
    assert!(seen.contains(&format!("b: {text}")));
    let saved: Vec<Entry> = talk
        .saved()
        .await
        .into_iter()
        .map(|saved| saved.entry)
        .collect();
    assert!(saved.contains(&result("a", &text, Vec::new())));
}
