//! JEV, a model of OpenRouter that only makes decisions.
//!
//! See <https://openrouter.ai/docs>. In 68 choices the old core saved, none failed, one took half a second, and all of them
//! cost less than a cent.
//!
//! `rating.rs` asks it how hard the work of a request is, and `deciding.rs` which of several ways fits. Both are optional.

mod deciding;
mod rating;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    models::{KeyPlace, KeySignIn, SignIn, Transport, WireFailure, WireRequest},
    protocol::{Cost, Credentials, ModelRef, Usage},
};

const ADDRESS: &str = "https://openrouter.ai/api/alpha/decisions";

/// Asks JEV. It answers how likely each choice is.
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

    /// Asks one question about a text. The error says why there is no answer.
    async fn ask<A: for<'a> Deserialize<'a>>(
        &self,
        text: &str,
        question: Value,
        with: &ModelRef,
    ) -> Result<(A, Usage), String> {
        let auth = self.sign_in.headers(&with.credential).await;
        let auth = auth.map_err(|error| error.to_string())?;
        let request = WireRequest {
            url: ADDRESS.into(),
            headers: vec![
                ("http-referer".into(), "https://rusty.dev".into()),
                ("x-title".into(), "Rusty".into()),
            ],
            body: Some(json!({
                "model": with.model.0,
                "state": text,
                "questions": { "question": question },
            })),
            starts_slowly: false,
        };
        let answer = self.network.fetch(request, &auth).await;
        let answer = answer.map_err(|failure| reason(&failure))?;
        let unknown = |_| "it gave an unknown answer".to_owned();
        let Answer { answers, usage } = serde_json::from_value(answer).map_err(unknown)?;
        let cost = |dollars: f64| Cost((dollars * 1e6).round() as u64);
        let usage = Usage {
            cost: usage.cost.map(cost),
            ..Usage::default()
        };
        Ok((answers.question, usage))
    }
}

#[derive(Deserialize)]
struct Answer<A> {
    answers: Answers<A>,
    #[serde(default)]
    usage: Used,
}

#[derive(Deserialize)]
struct Answers<A> {
    question: A,
}

#[derive(Default, Deserialize)]
struct Used {
    /// In dollars.
    cost: Option<f64>,
}

/// A share between 0 and 1 in percent.
fn percent(share: f64) -> u8 {
    (share.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn reason(failure: &WireFailure) -> String {
    match failure {
        WireFailure::Status { status, .. } => format!("OpenRouter answered with status {status}"),
        WireFailure::Connection(why) => format!("the connection failed ({why})"),
        WireFailure::TimedOut => "it took too long".into(),
        WireFailure::Cancelled => "it was stopped".into(),
    }
}
