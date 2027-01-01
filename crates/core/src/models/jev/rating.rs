//! Asks JEV how hard the work of a request is.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;

use super::{certainty, Jev};
use crate::protocol::{Level, ModelRef, NotRated, Rating, WorkRater, WorkToRate};

/// How many characters of a request are sent. Long pasted text says little about difficulty beyond its beginning.
const LONGEST_REQUEST: usize = 16_000;

const SETTING: &str = "A user sent this request to an AI assistant inside a code editor. The assistant can read and edit the \
     user's project files and run tools.";

const TASK: &str = "How capable must the AI model be to complete this request well? Choose the lowest level that is enough: \
     more capable models are slower and more expensive, so a stronger model than needed is a worse answer. Rate only the \
     request itself. What was said earlier only explains what the request is about.";

#[derive(Deserialize)]
struct Score {
    /// Between 0 and 1.
    confidence: Option<f64>,
    /// By the place of the level, so "0" is light.
    probabilities: BTreeMap<String, f64>,
}

#[async_trait]
impl WorkRater for Jev {
    async fn rate(&self, work: &WorkToRate, with: &ModelRef) -> Result<Rating, NotRated> {
        let question = json!({
            "type": "score",
            "instructions": TASK,
            "criteria": Level::ALL.map(covers),
        });
        let answer = self.ask::<Score>(&described(work), question, with).await;
        let (score, usage) = answer.map_err(|why| failed(&why))?;
        let likely = |level: &Level| {
            let place = (*level as usize).to_string();
            score.probabilities.get(&place).copied().unwrap_or_default()
        };
        if score.probabilities.is_empty() {
            return Err(failed("it gave no answer"));
        }
        let mut levels = Level::ALL;
        // Of two that are as likely, the higher one counts.
        levels.sort_by(|a, b| likely(b).total_cmp(&likely(a)).then(b.cmp(a)));
        Ok(Rating {
            level: levels[0],
            second: levels[1],
            certainty: certainty(score.confidence, &score.probabilities),
            usage,
        })
    }
}

fn described(work: &WorkToRate) -> String {
    let mut text = vec![SETTING.to_owned()];
    if !work.earlier.is_empty() {
        text.push(format!("Earlier in the chat:\n{}", work.earlier.join("\n")));
    }
    let request: String = work.request.chars().take(LONGEST_REQUEST).collect();
    text.push(format!("User request:\n{request}"));
    text.join("\n\n")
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

fn failed(why: &str) -> NotRated {
    NotRated(format!("JEV could not rate the work: {why}"))
}
