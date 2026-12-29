//! JEV, a model of OpenRouter that only makes decisions.
//!
//! See <https://openrouter.ai/docs>. In 68 choices the old core saved, none failed, one took half a second, and all of them
//! cost less than a cent.

use std::{collections::BTreeMap, sync::Arc};

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    models::{KeyPlace, KeySignIn, SignIn, Transport, WireFailure, WireRequest},
    protocol::{
        Cost, Credentials, Level, ModelRef, NotRated, Rating, Usage, WorkRater, WorkToRate,
    },
};

const ADDRESS: &str = "https://openrouter.ai/api/alpha/decisions";

/// How many characters of a request are sent. Long pasted text says little about difficulty beyond its beginning.
const LONGEST_REQUEST: usize = 16_000;

const SETTING: &str = "A user sent this request to an AI assistant inside a code editor. The assistant can read and edit the \
     user's project files and run tools.";

const TASK: &str = "How capable must the AI model be to complete this request well? Choose the lowest level that is enough: \
     more capable models are slower and more expensive, so a stronger model than needed is a worse answer. Rate only the \
     request itself. What was said earlier only explains what the request is about.";

/// Asks JEV. It answers how likely each level is.
pub struct Jev {
    network: Arc<dyn Transport>,
    sign_in: KeySignIn,
}

impl Jev {
    /// The credential of the model it is asked with has to be a key of OpenRouter.
    pub fn new(network: Arc<dyn Transport>, credentials: Arc<dyn Credentials>) -> Self {
        let sign_in = KeySignIn::new(credentials, KeyPlace::Bearer);
        Self { network, sign_in }
    }
}

#[async_trait]
impl WorkRater for Jev {
    async fn rate(&self, work: &WorkToRate, with: &ModelRef) -> Result<Rating, NotRated> {
        let auth = self.sign_in.headers(&with.credential).await;
        let auth = auth.map_err(|error| failed(&error.to_string()))?;
        let request = WireRequest {
            url: ADDRESS.into(),
            headers: vec![
                ("http-referer".into(), "https://rusty.dev".into()),
                ("x-title".into(), "Rusty".into()),
            ],
            body: Some(question(work, &with.model.0)),
            starts_slowly: false,
        };
        let answer = self.network.fetch(request, &auth).await;
        read(answer.map_err(|failure| failed(&reason(&failure)))?)
    }
}

fn question(work: &WorkToRate, model: &str) -> Value {
    let mut state = vec![SETTING.to_owned()];
    if !work.earlier.is_empty() {
        state.push(format!("Earlier in the chat:\n{}", work.earlier.join("\n")));
    }
    let request: String = work.request.chars().take(LONGEST_REQUEST).collect();
    state.push(format!("User request:\n{request}"));
    json!({
        "model": model,
        "state": state.join("\n\n"),
        "questions": { "level": {
            "type": "score",
            "instructions": TASK,
            "criteria": Level::ALL.map(covers),
        } },
    })
}

/// What a level stands for.
fn covers(level: Level) -> &'static str {
    match level {
        Level::Light => {
            "Light: Conversation, factual or general-knowledge questions, explaining a concept or a short piece of code, and \
             small single-file edits such as renames, typo fixes, or formatting."
        }
        Level::Standard => {
            "Standard: Typical development work: implementing a feature or fixing a bug across a few files, writing tests, \
             reviewing a change, or debugging with a clear error message."
        }
        Level::Heavy => {
            "Heavy: Hard, open-ended work: architecture or design decisions, large refactors across many files, subtle bugs \
             such as concurrency or performance problems, and long multi-step agent tasks."
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    answers: Answers,
    #[serde(default)]
    usage: Used,
}

#[derive(Deserialize)]
struct Answers {
    level: Score,
}

#[derive(Deserialize)]
struct Score {
    /// Between 0 and 1.
    confidence: f64,
    /// By the place of the level, so "0" is light.
    probabilities: BTreeMap<String, f64>,
}

#[derive(Default, Deserialize)]
struct Used {
    /// In dollars.
    cost: Option<f64>,
}

fn read(answer: Value) -> Result<Rating, NotRated> {
    let unknown = |_| failed("it gave an unknown answer");
    let Answer { answers, usage } = serde_json::from_value(answer).map_err(unknown)?;
    let Score {
        confidence,
        probabilities,
    } = answers.level;
    let likely = |level: &Level| {
        let place = (*level as usize).to_string();
        probabilities.get(&place).copied().unwrap_or_default()
    };
    if probabilities.is_empty() {
        return Err(failed("it gave no answer"));
    }
    let mut levels = Level::ALL;
    // Of two that are as likely, the higher one counts.
    levels.sort_by(|a, b| likely(b).total_cmp(&likely(a)).then(b.cmp(a)));
    Ok(Rating {
        level: levels[0],
        second: levels[1],
        certainty: (confidence.clamp(0.0, 1.0) * 100.0).round() as u8,
        usage: Usage {
            cost: usage
                .cost
                .map(|dollars| Cost((dollars * 1e6).round() as u64)),
            ..Usage::default()
        },
    })
}

fn reason(failure: &WireFailure) -> String {
    match failure {
        WireFailure::Status { status, .. } => format!("OpenRouter answered with status {status}"),
        WireFailure::Connection(why) => format!("the connection failed ({why})"),
        WireFailure::TimedOut => "it took too long".into(),
        WireFailure::Cancelled => "it was stopped".into(),
    }
}

fn failed(why: &str) -> NotRated {
    NotRated(format!("JEV could not rate the work: {why}"))
}
