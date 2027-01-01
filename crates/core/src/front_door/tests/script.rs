//! A provider whose models do what a test wrote down.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::{
    models::{Integration, ModelList},
    protocol::{
        Abilities, CallId, Cost, CredentialName, Detail, IntegrationName, Model, ModelError,
        ModelInfo, ModelInput, ModelName, Reply, ReplyPart, RunScope, StopReason, Tokens,
        ToolArguments, ToolCallRequest, Usage,
    },
};

/// What the model does when it is asked.
pub enum Turn {
    Say(&'static str),
    Call(&'static str, Value),
    /// Several calls in one reply.
    Calls(Vec<(&'static str, Value)>),
    /// Waits until the test goes on, or the run is stopped.
    WaitFor(Arc<Notify>, &'static str),
    /// The provider cannot be reached.
    Offline,
    Crash,
}

/// Every model of this integration follows one script.
#[derive(Default)]
pub struct Script {
    turns: Mutex<VecDeque<Turn>>,
    pub inputs: Mutex<Vec<ModelInput>>,
    /// Which model got each input.
    pub asked: Mutex<Vec<String>>,
}

impl Script {
    pub fn new(turns: Vec<Turn>) -> Arc<Self> {
        Arc::new(Self {
            turns: Mutex::new(turns.into()),
            ..Self::default()
        })
    }
}

struct ScriptedIntegration(IntegrationName, Arc<Script>);

struct ScriptedModel(ModelInfo, Arc<Script>);

#[async_trait]
impl Integration for ScriptedIntegration {
    fn name(&self) -> &IntegrationName {
        &self.0
    }

    async fn list_models(&self, _: &CredentialName) -> Result<ModelList, ModelError> {
        let models = ["large", "small"].map(|name| self.unlisted(&ModelName(name.into())));
        Ok(ModelList {
            models: models.to_vec(),
            suggested: None,
        })
    }

    fn unlisted(&self, name: &ModelName) -> ModelInfo {
        ModelInfo {
            name: name.clone(),
            label: name.0.clone(),
            context_window: Tokens(100_000),
            max_output: Tokens(8_000),
            can: Abilities {
                use_tools: true,
                ..Abilities::default()
            },
            efforts: Vec::new(),
            route: None,
        }
    }

    /// `own` is like a server of the user, and the only one that tells the cost.
    fn needs_credential(&self) -> bool {
        self.0 .0 != "own"
    }

    fn tells_cost(&self) -> bool {
        self.0 .0 == "own"
    }

    fn model(&self, info: ModelInfo, _: CredentialName) -> Result<Arc<dyn Model>, ModelError> {
        if info.name.0 == "broken" {
            return Err(ModelError::SignInNeeded);
        }
        Ok(Arc::new(ScriptedModel(info, self.1.clone())))
    }
}

#[async_trait]
impl Model for ScriptedModel {
    fn info(&self) -> &ModelInfo {
        &self.0
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let Script { inputs, asked, .. } = &*self.1;
        inputs
            .lock()
            .expect("no crash holds it")
            .push(input.clone());
        let name = self.0.name.0.clone();
        asked.lock().expect("no crash holds it").push(name);
        // Only the small one costs something, so that a test can tell them apart.
        let cost = (self.0.name.0 == "small").then_some(Cost(5));
        let priced = |mut reply: Reply| {
            reply.usage.cost = cost;
            reply
        };
        let turn = self.1.turns.lock().expect("no crash holds it").pop_front();
        match turn.expect("the run asks no more than expected") {
            Turn::Say(text) => Ok(priced(says(text))),
            Turn::Call(tool, arguments) => Ok(calls(vec![(tool, arguments)])),
            Turn::Calls(several) => Ok(calls(several)),
            Turn::WaitFor(go_on, text) => tokio::select! {
                () = go_on.notified() => Ok(says(text)),
                () = scope.cancel.cancelled() => Err(ModelError::Cancelled),
            },
            Turn::Offline => Err(ModelError::Temporary(Detail {
                text: "no network".into(),
            })),
            Turn::Crash => panic!("a bug, as this test wants"),
        }
    }
}

fn says(text: &str) -> Reply {
    Reply {
        parts: vec![ReplyPart::Text(text.into())],
        stop: StopReason::Finished,
        usage: Usage::default(),
        keep: None,
    }
}

fn calls(calls: Vec<(&str, Value)>) -> Reply {
    let request = |(tool, arguments): (&str, Value)| {
        ReplyPart::ToolCall(ToolCallRequest {
            call: CallId(Uuid::new_v4().to_string()),
            name: tool.into(),
            arguments: ToolArguments::Json(arguments),
        })
    };
    Reply {
        parts: calls.into_iter().map(request).collect(),
        stop: StopReason::ToolCalls,
        ..says("")
    }
}

pub fn integration(script: &Arc<Script>) -> Arc<dyn Integration> {
    integration_named("test", script)
}

pub fn integration_named(name: &str, script: &Arc<Script>) -> Arc<dyn Integration> {
    let name = IntegrationName(name.into());
    Arc::new(ScriptedIntegration(name, script.clone()))
}

/// Changes `a.txt` to "two".
pub fn change() -> Turn {
    let change =
        json!({ "kind": "replace", "path": "a.txt", "old_text": "one", "new_text": "two" });
    Turn::Call("apply_changes", json!({ "changes": [change] }))
}

/// Runs a program.
pub fn run_program(program: &str, arguments: &[&str]) -> Turn {
    let arguments = json!({ "program": program, "arguments": arguments });
    Turn::Call("run_command", arguments)
}
