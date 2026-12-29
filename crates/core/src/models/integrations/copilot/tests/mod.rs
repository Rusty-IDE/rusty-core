mod listing;
mod login;
mod old_sign_in;
mod real;
mod sending;
mod sign_in;

use std::sync::Arc;

use serde_json::json;

use super::Copilot;
use crate::{
    protocol::CredentialName,
    test_support::{
        fake_provider::{FakeCredentials, FakeProvider},
        Watch,
    },
};

fn mine() -> CredentialName {
    CredentialName("mine".into())
}

fn copilot(host: &str, provider: &Arc<FakeProvider>) -> Copilot {
    let saved = json!({ "host": host, "access_token": "a" }).to_string();
    let credentials = Arc::new(FakeCredentials::holding(&saved));
    let clock = Watch::database().1;
    Copilot::new(host, "app", provider.clone(), credentials, clock).expect("a known address")
}
