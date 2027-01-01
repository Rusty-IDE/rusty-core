use std::sync::Arc;

use serde_json::{json, Value};

use super::Jev;
use crate::{
    models::Http,
    protocol::{
        Cost, CredentialName, Decider as _, IntegrationName, Level, ModelName, ModelRef, NotRated,
        PossibleWay, Rating, ToDecide, WorkRater, WorkToRate,
    },
    test_support::fake_provider::{locked, status, FakeCredentials, FakeProvider},
};

fn jev_model() -> ModelRef {
    ModelRef {
        integration: IntegrationName("openrouter".into()),
        model: ModelName("~typesafe/jev-latest".into()),
        credential: CredentialName("key of the user".into()),
        effort: None,
    }
}

fn work(request: &str) -> WorkToRate {
    WorkToRate {
        earlier: vec!["User: plan it".into()],
        request: request.into(),
    }
}

async fn rated(answer: Value) -> Result<Rating, NotRated> {
    let jev = Jev::new(
        Arc::new(FakeProvider::giving(vec![Ok(answer)])),
        Arc::new(FakeCredentials::holding("key")),
    );
    jev.rate(&work("build it"), &jev_model()).await
}

fn answer(confidence: f64, probabilities: Value) -> Value {
    let level =
        json!({ "type": "score", "confidence": confidence, "probabilities": probabilities });
    json!({ "answers": { "question": level }, "usage": { "cost": 0.000_12 } })
}

#[tokio::test]
async fn the_most_likely_level_comes_with_the_next_one() {
    let answer = answer(0.525, json!({ "0": 0.5, "1": 0.1, "2": 0.4 }));
    let rating = rated(answer).await.expect("it is rated");
    assert_eq!((rating.level, rating.second), (Level::Light, Level::Heavy));
    assert_eq!((rating.certainty, rating.usage.cost), (53, Some(Cost(120))));
}

#[tokio::test]
async fn of_two_levels_that_are_as_likely_the_higher_one_counts() {
    let answer = answer(0.5, json!({ "0": 0.5, "1": 0.5 }));
    let rating = rated(answer).await.expect("it is rated");
    assert_eq!(rating.level, Level::Standard);
}

#[tokio::test]
async fn an_answer_that_makes_no_sense_is_no_rating() {
    for wrong in [json!({}), json!({ "answers": {} }), answer(1.0, json!({}))] {
        assert!(rated(wrong.clone()).await.is_err(), "{wrong}");
    }
}

#[tokio::test]
async fn it_is_asked_with_the_key_and_without_the_users_models() {
    let provider = Arc::new(FakeProvider::giving(vec![Err(status(503, "down"))]));
    let credentials = Arc::new(FakeCredentials::holding("key"));
    let jev = Jev::new(provider.clone(), credentials);
    let long = "x".repeat(20_000);
    let NotRated(why) = jev
        .rate(&work(&long), &jev_model())
        .await
        .expect_err("it is down");
    assert!(why.contains("503"), "{why}");

    let address = locked(&provider.asked)[0].url.clone();
    assert_eq!(address, "https://openrouter.ai/api/v1/decisions");
    let body = provider.body(0);
    assert_eq!(body["model"], "~typesafe/jev-latest");
    let state = body["state"].as_str().expect("a text");
    assert!(state.contains("Earlier in the chat:\nUser: plan it"));
    assert_eq!(state.matches('x').count(), 16_000);
    let criteria = body["questions"]["question"]["criteria"].as_array();
    let first = |level: &Value| {
        level
            .as_str()
            .and_then(|text| text.split(':').next().map(str::to_owned))
    };
    let names: Vec<_> = criteria.expect("a list").iter().filter_map(first).collect();
    assert_eq!(names, ["Light", "Standard", "Heavy"]);
    let signed = locked(&provider.signed);
    assert_eq!(
        *signed,
        [("authorization".to_owned(), "Bearer key".to_owned())]
    );
}

#[tokio::test]
async fn the_user_reads_what_openrouter_says_about_a_failure() {
    let body = r#"{"error":{"message":"No endpoints found","code":404}}"#;
    for (body, expected) in [
        (body, "status 404, \"No endpoints found\""),
        ("<html>", "status 404"),
    ] {
        let provider = Arc::new(FakeProvider::giving(vec![Err(status(404, body))]));
        let jev = Jev::new(provider, Arc::new(FakeCredentials::holding("key")));
        let failed = jev.rate(&work("build it"), &jev_model()).await;
        let NotRated(why) = failed.expect_err("it is not there");
        assert!(why.ends_with(expected), "{why}");
    }
}

#[tokio::test]
async fn without_a_confidence_the_likeliest_level_says_how_sure_it_is() {
    let level =
        json!({ "type": "score", "score": 1.9, "probabilities": { "0": 0, "1": 0.1, "2": 0.9 } });
    let rating = rated(json!({ "answers": { "question": level } })).await;
    let rating = rating.expect("it is rated");
    assert_eq!((rating.level, rating.certainty), (Level::Heavy, 90));
}

#[tokio::test]
async fn it_picks_one_of_the_ways_or_wants_more_facts() {
    let what = ToDecide {
        question: "What is wrong?".into(),
        known: "Facts".into(),
        ways: ["test", "code"].map(way).into(),
    };
    for (choice, needs_facts) in [("code", false), ("need_more_facts", true)] {
        let probabilities = json!({ "code": 0.8, "need_more_facts": 0.2 });
        let question = json!({ "type": "choice", "choice": choice, "confidence": 0.7, "probabilities": probabilities });
        let answer = json!({ "answers": { "question": question } });
        let provider = Arc::new(FakeProvider::giving(vec![Ok(answer)]));
        let jev = Jev::new(provider.clone(), Arc::new(FakeCredentials::holding("key")));
        let decision = jev.decide(&what, &jev_model()).await;
        let decision = decision.expect("it decides");
        assert_eq!(decision.likely, [0, 80]);
        assert_eq!(
            (decision.certainty, decision.needs_facts),
            (70, needs_facts)
        );
        let criteria = &provider.body(0)["questions"]["question"]["criteria"];
        assert_eq!(criteria["code"], "It is the code.");
        assert!(criteria["need_more_facts"].is_string());
    }
}

fn way(name: &str) -> PossibleWay {
    PossibleWay {
        name: name.into(),
        right_when: format!("It is the {name}."),
    }
}

/// Shows how JEV rates a few requests: `OPENROUTER_API_KEY=… cargo test -p rusty-core --lib real_jev -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "asks the real JEV"]
async fn real_jev_rates() {
    let key = std::env::var("OPENROUTER_API_KEY").expect("a key of OpenRouter");
    let network = Arc::new(Http::new().expect("there is a network"));
    let jev = Jev::new(network, Arc::new(FakeCredentials::holding(&key)));
    let plan = "Assistant: The plan: split the scheduler into three services with a new protocol. Shall I build it?";
    for (earlier, request) in [
        (vec![], "What does this function return?"),
        (
            vec![],
            "Redesign the scheduler so that it works across machines.",
        ),
        (vec![], "Build it"),
        (vec![plan.into()], "Build it"),
        (
            vec![plan.into()],
            "Thanks! What does the word protocol mean?",
        ),
    ] {
        let work = WorkToRate {
            earlier,
            request: request.into(),
        };
        let rating = jev.rate(&work, &jev_model()).await.expect("it is rated");
        println!(
            "{:?} {}% (then {:?}): {work:?}",
            rating.level, rating.certainty, rating.second
        );
    }
}
