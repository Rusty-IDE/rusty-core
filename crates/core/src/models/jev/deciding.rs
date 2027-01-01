//! Asks JEV which of several ways fits.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{certainty, percent, Jev};
use crate::protocol::{Decider, Decision, ModelRef, NotDecided, ToDecide};

const SETTING: &str = "An AI coding agent is working on a user's request inside a code editor. It gathered the facts below \
     and needs a decision before it continues.";

/// The way out when the facts support nothing. Without it, JEV would have to pick a way in any case.
const MORE_FACTS: &str = "need_more_facts";

const WHEN_MORE_FACTS: &str =
    "None of the others can be chosen yet: the facts are not enough to tell which one is right.";

#[derive(Deserialize)]
struct Choice {
    choice: String,
    /// Between 0 and 1.
    confidence: Option<f64>,
    /// By the name of the way.
    probabilities: BTreeMap<String, f64>,
}

#[async_trait]
impl Decider for Jev {
    async fn decide(&self, what: &ToDecide, with: &ModelRef) -> Result<Decision, NotDecided> {
        let text = format!("{SETTING}\n\n{}", what.known);
        let ways = what.ways.iter();
        let ways = ways.map(|way| (way.name.as_str(), way.right_when.as_str()));
        let criteria: BTreeMap<_, _> = ways.chain([(MORE_FACTS, WHEN_MORE_FACTS)]).collect();
        let question: Value = json!({
            "type": "choice",
            "instructions": what.question,
            "criteria": criteria,
        });
        let answer = self.ask::<Choice>(&text, question, with).await;
        let (answer, usage) = answer.map_err(NotDecided)?;
        let likely = |name: &str| answer.probabilities.get(name).copied().unwrap_or_default();
        Ok(Decision {
            likely: what
                .ways
                .iter()
                .map(|way| percent(likely(&way.name)))
                .collect(),
            needs_facts: answer.choice == MORE_FACTS,
            certainty: certainty(answer.confidence, &answer.probabilities),
            usage,
        })
    }
}
