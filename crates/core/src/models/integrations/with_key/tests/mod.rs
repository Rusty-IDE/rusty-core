mod errors;
mod listing;
mod own_server;
mod real;
mod sending;

use std::sync::Arc;

use serde_json::Value;

use super::{KeyProvider, OwnServer, QwenRegion, ServerFormat};
use crate::{
    models::{Integration, KeyPlace},
    protocol::{CredentialName, ModelInfo, ModelInput, Reply},
    test_support::{
        fake_provider::{FakeCredentials, FakeProvider},
        run_scope,
    },
};

fn mine() -> CredentialName {
    CredentialName("mine".into())
}

/// A key as it is often copied.
fn key() -> Arc<FakeCredentials> {
    Arc::new(FakeCredentials::holding(" my-key\n"))
}

type Create = fn(Arc<FakeProvider>) -> KeyProvider;

const OPENROUTER: Create = |provider| KeyProvider::openrouter(provider, key());
const ZEN: Create = |provider| KeyProvider::opencode_zen(provider, key());
const GO: Create = |provider| KeyProvider::opencode_go(provider, key());
const OPENAI: Create = |provider| KeyProvider::openai(provider, key());
const ANTHROPIC: Create = |provider| KeyProvider::anthropic(provider, key());
const MISTRAL: Create = |provider| KeyProvider::mistral(provider, key());
const DEEPSEEK: Create = |provider| KeyProvider::deepseek(provider, key());
const QWEN: Create = |provider| KeyProvider::qwen(QwenRegion::Singapore, provider, key());
const TOKEN_PLAN: Create = |provider| KeyProvider::qwen_token_plan(provider, key());
const CODING_PLAN: Create = |provider| KeyProvider::qwen_coding_plan(provider, key());
const OWN: Create = |provider| KeyProvider::own_server("lab", own_server(), provider, key());

/// It wants a key, and speaks Chat Completions.
fn own_server() -> OwnServer {
    OwnServer {
        address: " http://localhost:1/v1/ ".into(),
        format: ServerFormat::ChatCompletions,
        key: KeyPlace::Bearer,
        headers: vec![],
        window: None,
        usual_window: None,
        longest_reply: None,
        efforts: vec![],
    }
}

/// The models that come out of this list.
async fn listed(create: Create, list: Value) -> Vec<ModelInfo> {
    let provider = Arc::new(FakeProvider::giving(vec![Ok(list)]));
    let list = create(provider).list_models(&mine()).await;
    list.expect("a list").models
}

async fn ask(provider: &KeyProvider, info: ModelInfo, input: &ModelInput) -> Reply {
    let model = provider.model(info, mine()).expect("it can be made");
    model.reply(input, &run_scope()).await.expect("a reply")
}
