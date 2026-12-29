//! Requests that say Auto.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use serde_json::json;

use super::{
    script::Turn,
    support::{bench, bench_built, message, named, Bench, User, CHAT},
};
use crate::{
    context::conversation::StoredConversation,
    front_door::{pick_model::work_to_rate, StartError},
    protocol::{
        CallId, Cost, Effort, Entry, EntryNumber, Level, LevelModels, ModelChoice, ModelPick,
        ModelRef, NotRated, Rating, Reason, Reply, ReplyPart, RunEvent, SavedEntry, StopReason,
        Timestamp, ToolArguments, ToolCallRequest, Undone, Usage, WorkRater, WorkToRate,
    },
    recipe::{RecipeBuilder, WantedTools},
};

/// Gives prepared answers, and remembers what it was asked.
#[derive(Default)]
struct Prepared {
    ratings: Mutex<VecDeque<Result<Rating, NotRated>>>,
    asked: Mutex<Vec<(WorkToRate, String)>>,
}

#[async_trait]
impl WorkRater for Prepared {
    async fn rate(&self, work: &WorkToRate, with: &ModelRef) -> Result<Rating, NotRated> {
        let asked = (work.clone(), with.model.0.clone());
        self.asked.lock().expect("no crash holds it").push(asked);
        let mut ratings = self.ratings.lock().expect("no crash holds it");
        ratings.pop_front().expect("one more rating")
    }
}

fn rated(level: Level, second: Level, certainty: u8) -> Result<Rating, NotRated> {
    Ok(Rating {
        level,
        second,
        certainty,
        usage: Usage {
            cost: Some(Cost(120)),
            ..Usage::default()
        },
    })
}

fn none() -> Result<Rating, NotRated> {
    Err(NotRated("JEV is down".into()))
}

fn rating(ratings: Vec<Result<Rating, NotRated>>, turns: Vec<Turn>) -> (Bench, Arc<Prepared>) {
    let rater = Arc::new(Prepared {
        ratings: Mutex::new(ratings.into()),
        ..Prepared::default()
    });
    let used = rater.clone();
    let bench = bench_built(User::default(), turns, |builder| builder.rater(used));
    (bench, rater)
}

fn auto(text: &str) -> RecipeBuilder {
    let models = ModelChoice::Auto(Box::new(LevelModels {
        light: ModelRef {
            effort: Some(Effort::Low),
            ..named("test", "small")
        },
        standard: named("test", "medium"),
        heavy: named("test", "large"),
        rated_by: named("test", "rater"),
    }));
    RecipeBuilder::new(CHAT, message(text), models, WantedTools::Usual)
}

fn pick(events: &[RunEvent]) -> &ModelPick {
    let Some(RunEvent::ModelPicked(pick)) = events.get(1) else {
        panic!("it follows the pass: {events:?}");
    };
    pick
}

/// Which level each message gets in one chat, and why.
async fn levels(ratings: Vec<Result<Rating, NotRated>>) -> Vec<(Level, String)> {
    let turns = ratings.iter().map(|_| Turn::Say("ok")).collect();
    let messages = ratings.len();
    let (bench, _) = rating(ratings, turns);
    let mut levels = Vec::new();
    for _ in 0..messages {
        let events = bench.run(auto("go on")).await;
        let pick = pick(&events);
        levels.push((pick.level, pick.reason.0.clone()));
    }
    levels
}

#[tokio::test]
async fn the_level_of_the_work_decides_the_model() {
    for (level, model) in [
        (Level::Light, "small"),
        (Level::Standard, "medium"),
        (Level::Heavy, "large"),
    ] {
        let (bench, rater) = rating(vec![rated(level, Level::Light, 60)], vec![Turn::Say("ok")]);
        let events = bench.run(auto("do it")).await;
        assert!(matches!(events[0], RunEvent::LetIn(_)));
        let pick = pick(&events);
        assert_eq!((pick.level, &*pick.model.model.0), (level, model));
        assert_eq!(pick.reason.0, format!("{} work, 60% sure", level.name()));
        assert_eq!(*bench.script.asked.lock().unwrap(), [model]);
        assert_eq!(rater.asked.lock().unwrap()[0].1, "rater");
        assert_eq!(bench.saved::<String>("model"), format!("test/{model}"));
        assert!(bench.saved::<i64>("cost_millionths") >= 120);
        let effort = bench.script.inputs.lock().unwrap()[0].settings.effort;
        assert_eq!(effort, (level == Level::Light).then_some(Effort::Low));
    }
}

#[tokio::test]
async fn an_unsure_rating_of_a_new_chat_goes_up_when_that_is_the_next_likely() {
    for (level, second, expected) in [
        (Level::Light, Level::Heavy, Level::Standard),
        (Level::Standard, Level::Heavy, Level::Heavy),
        (Level::Standard, Level::Light, Level::Standard),
        (Level::Heavy, Level::Standard, Level::Heavy),
    ] {
        let got = levels(vec![rated(level, second, 59)]).await;
        assert_eq!(got[0].0, expected, "{level:?} {second:?}");
    }
}

#[tokio::test]
async fn an_open_chat_changes_its_level_only_when_the_rating_is_sure() {
    let got = levels(vec![
        rated(Level::Heavy, Level::Standard, 90),
        rated(Level::Light, Level::Standard, 59),
        none(),
        rated(Level::Light, Level::Standard, 60),
        rated(Level::Heavy, Level::Light, 20),
    ])
    .await;
    let expected = [
        (Level::Heavy, "heavy work, 90% sure"),
        (
            Level::Heavy,
            "light work, 59% sure, so the chat stays at heavy work",
        ),
        (Level::Heavy, "JEV is down. The chat stays at heavy work"),
        (Level::Light, "light work, 60% sure"),
        (
            Level::Light,
            "heavy work, 20% sure, so the chat stays at light work",
        ),
    ];
    assert_eq!(got, expected.map(|(level, why)| (level, why.to_owned())));
}

#[tokio::test]
async fn without_a_rating_the_user_of_a_new_chat_picks_and_gets_the_message_back() {
    let (bench, _) = rating(vec![none()], Vec::new());
    let refused = bench.core.start(auto("do it").build()).await;
    let Err(StartError::Unavailable(why)) = refused else {
        panic!("it has no model");
    };
    assert_eq!(why.0, "JEV is down. Pick a model for this message.");
    let chat = bench.core.chat(CHAT).await.unwrap();
    assert!(chat.entries.is_empty());
    assert_eq!(bench.saved_outcome(), "Failed");
}

#[tokio::test]
async fn auto_without_a_rater_is_refused() {
    let bench = bench(Vec::new());
    let refused = bench.core.start(auto("do it").build()).await;
    let Err(StartError::Rejected(rejection)) = refused else {
        panic!("it is not possible");
    };
    let why = "Automatic model selection is not set up. Pick a model.";
    assert_eq!(rejection.reasons, [Reason::new(why)]);
}

#[tokio::test]
async fn the_rater_reads_what_was_said_before_in_short_and_no_secrets() {
    let secret = "sk-aaaaaaaaaaaaaaaaaaaaaaaa";
    let sure = || rated(Level::Light, Level::Standard, 99);
    let turns = vec![
        Turn::Say("The plan is ready."),
        Turn::Call("read_file", json!({ "path": "a.txt" })),
        Turn::Say("Built."),
        Turn::Say("ok"),
    ];
    let (bench, rater) = rating(vec![sure(), sure(), sure()], turns);
    let long = format!("plan {} the end", "x".repeat(3_000));
    bench.run(auto(&long)).await;
    bench.run(auto(&format!("build it with {secret}"))).await;
    bench.run(auto(&format!("and {secret} again"))).await;
    let asked = rater.asked.lock().unwrap();
    assert!(asked[0].0.earlier.is_empty(), "a chat begins with nothing");
    let WorkToRate { earlier, request } = &asked[2].0;
    assert_eq!(request, "and [REDACTED] again");
    assert!(earlier[0].starts_with("User: plan xxx") && earlier[0].ends_with("the end"));
    assert!(earlier[0].len() < 1_100);
    let rest = [
        "Assistant: The plan is ready.",
        "User: build it with [REDACTED]",
        "Assistant: Built.",
    ];
    assert_eq!(earlier[1..], rest);
}

#[test]
fn undone_work_and_steps_on_the_way_are_not_read() {
    let reply = |parts: Vec<ReplyPart>| {
        Entry::Reply(Reply {
            parts,
            stop: StopReason::Finished,
            usage: Usage::default(),
            keep: None,
        })
    };
    let says = |text: &str| ReplyPart::Text(text.into());
    let call = ReplyPart::ToolCall(ToolCallRequest {
        call: CallId("1".into()),
        name: "read_file".into(),
        arguments: ToolArguments::Json(json!({})),
    });
    let undone = Entry::Undone(Undone {
        first: EntryNumber(2),
        why: Reason::new("stopped"),
        commands: Vec::new(),
        left: Vec::new(),
    });
    let entries = [
        reply(vec![says("Kept.")]),
        Entry::User(message("Wrong way.")),
        undone,
        reply(vec![says("Let me look."), call]),
        reply(vec![says("Found.")]),
    ];
    let saved = (1..).zip(entries).map(|(number, entry)| SavedEntry {
        number: EntryNumber(number),
        at: Timestamp::default(),
        run: None,
        entry,
    });
    let chat = StoredConversation {
        entries: saved.collect(),
        ..StoredConversation::default()
    };
    let work = work_to_rate(&message("go on"), &chat);
    assert_eq!(work.earlier, ["Assistant: Kept.", "Assistant: Found."]);
}

#[tokio::test]
async fn a_sub_agent_uses_the_picked_model_and_is_not_rated() {
    let turns = vec![
        Turn::Call("start_agent", json!({ "task": "look" })),
        Turn::Say("found"),
        Turn::Say("done"),
    ];
    let (bench, rater) = rating(vec![rated(Level::Heavy, Level::Light, 80)], turns);
    bench.run(auto("do it")).await;
    assert_eq!(*bench.script.asked.lock().unwrap(), ["large"; 3]);
    assert_eq!(rater.asked.lock().unwrap().len(), 1);
}
