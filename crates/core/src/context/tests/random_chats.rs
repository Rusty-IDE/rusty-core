//! What must be true for every conversation, tried with many random ones.

use super::support::{calls, long, read, result, says, texts, user, Talk};
use crate::{
    context::conversation::undone,
    protocol::{Entry, EntryNumber, FilePart, HistoryItem, Reason},
    test_support::fake_model,
};

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        (self.0 >> 33) % most
    }
}

#[tokio::test]
async fn every_input_is_whole() {
    let mut shortened = 0;
    for seed in 0..60 {
        let mut dice = Dice(seed);
        let summariser = match dice.below(3) {
            0 => fake_model::fails(),
            _ => fake_model::says("a summary"),
        };
        let mut talk = Talk::new(30_000, summariser).await;
        let mut pinned = Vec::new();
        for turn in 0..40 {
            step(&mut talk, &mut dice, turn, &mut pinned).await;
            let built = talk.next().await;
            shortened += usize::from(built.compaction.is_some());
            every_call_has_its_results(&built.input.history);
            let seen = texts(&built).join("\n");
            assert!(
                pinned.iter().all(|text: &String| seen.contains(text)),
                "{seed} {turn}"
            );
        }
    }
    assert!(shortened > 100, "{shortened}");
}

async fn step(talk: &mut Talk, dice: &mut Dice, turn: u64, pinned: &mut Vec<String>) {
    match dice.below(6) {
        0 => talk.add(user(&long(&format!("u{turn}"), 50))).await,
        1 => {
            let text = format!("answer {turn}.");
            talk.add(says(&text)).await;
            if pinned.len() < 5 {
                talk.pin(talk.saved().await.len() as u64).await;
                pinned.push(text);
            }
        }
        2 if turn.is_multiple_of(5) => {
            let entries = talk.saved().await;
            let first = EntryNumber(dice.below(entries.len() as u64 + 1).max(1));
            talk.add(undone(
                &entries,
                first,
                Reason::new("it failed"),
                Vec::new(),
            ))
            .await;
        }
        _ => {
            let names: Vec<_> = (0..=dice.below(3))
                .map(|call| format!("{turn}-{call}"))
                .collect();
            talk.add(calls(&names.iter().map(String::as_str).collect::<Vec<_>>()))
                .await;
            // Sometimes the app was closed before the last result.
            for name in &names[..names.len() - usize::from(dice.below(8) == 0)] {
                let size = dice.below(12_000) as usize;
                let fact = read(&format!("{}.rs", dice.below(4)), FilePart::Whole);
                talk.add(result(name, &long("r", size), vec![fact])).await;
            }
        }
    }
}

fn every_call_has_its_results(history: &[HistoryItem]) {
    let mut open = Vec::new();
    for item in history {
        if let HistoryItem::Entry(Entry::ToolResult { call, .. }) = item {
            let place = open.iter().position(|waiting| waiting == call);
            open.remove(place.expect("a result follows its call"));
            continue;
        }
        assert!(open.is_empty(), "a call has no result");
        if let HistoryItem::Entry(Entry::Reply(reply)) = item {
            open = reply
                .tool_calls()
                .into_iter()
                .map(|call| call.call)
                .collect();
        }
    }
    assert!(open.is_empty(), "the last call has no result");
}
