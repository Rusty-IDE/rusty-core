use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use serde_json::{json, Value};

use super::{ask, key, mine, own_server, sending::hi, KeyProvider, OwnServer, ServerFormat};
use crate::{
    models::{
        formats::tests::{input, user},
        Integration, KeyPlace, WireRequest,
    },
    protocol::{
        CredentialError, CredentialName, Credentials, Effort, ModelError, ModelInfo, ModelName,
        Secret, Tokens,
    },
    test_support::fake_provider::{locked, FakeProvider},
};

/// Several credentials, by name.
struct Named(HashMap<&'static str, &'static str>);

#[async_trait]
impl Credentials for Named {
    async fn get(&self, name: &CredentialName) -> Result<Secret, CredentialError> {
        let found = self.0.get(name.0.as_str());
        let missing = || CredentialError::Missing(name.clone());
        found
            .map(|text| Secret::new((*text).into()))
            .ok_or_else(missing)
    }

    async fn replace(&self, _: &CredentialName, _: Secret) -> Result<(), CredentialError> {
        Err(CredentialError::Unavailable("full".into()))
    }
}

fn connect(server: OwnServer, provider: Arc<FakeProvider>) -> KeyProvider {
    let credentials = Named([("mine", "my-key"), ("team", "blue")].into());
    KeyProvider::own_server("lab", server, provider, Arc::new(credentials))
}

fn assumed(server: OwnServer) -> ModelInfo {
    connect(server, Arc::default()).unlisted(&ModelName("x".into()))
}

/// Asks for the list and then the model `x`. Both have to be signed with this key and the header of the server.
async fn is_asked(format: ServerFormat, path: &str, place: KeyPlace, key: Option<(&str, &str)>) {
    let fake = Arc::new(FakeProvider::answering(vec![Ok(hi(path))]));
    locked(&fake.values).push_back(Ok(json!([])));
    let server = OwnServer {
        format,
        key: place,
        headers: vec![("x-team".into(), CredentialName("team".into()))],
        ..own_server()
    };
    let provider = connect(server, fake.clone());
    let signed = key.into_iter().chain([("x-team", "blue")]);
    let signed: Vec<_> = signed
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();

    let list = provider.list_models(&mine()).await;
    assert!(list.is_ok(), "{list:?}");
    assert_eq!(*locked(&fake.signed), signed);
    let info = provider.unlisted(&ModelName("x".into()));
    let reply = ask(&provider, info, &input(vec![user("hello")])).await;
    assert_eq!(reply.text(), "hi");
    assert_eq!(*locked(&fake.signed), signed);

    let asked = locked(&fake.asked);
    assert_eq!(asked[1].url, format!("http://localhost:1/v1{path}"));
    assert!(asked[1].starts_slowly && !asked[0].starts_slowly);
    let has_version = |request: &WireRequest| !request.headers.is_empty();
    let is_messages = path == "/messages";
    assert!(asked
        .iter()
        .all(|request| has_version(request) == is_messages));
}

/// The place of the key does not depend on the format.
#[tokio::test]
async fn it_is_asked_in_its_format_with_its_key_and_headers() {
    let bearer = Some(("authorization", "Bearer my-key"));
    let own = Some(("x-api-key", "my-key"));
    let in_own = || KeyPlace::Header("x-api-key".into());
    let chat = ServerFormat::ChatCompletions;
    is_asked(chat, "/chat/completions", KeyPlace::Nowhere, None).await;
    is_asked(ServerFormat::Responses, "/responses", in_own(), own).await;
    is_asked(ServerFormat::Messages, "/messages", in_own(), own).await;
    is_asked(
        ServerFormat::Messages,
        "/messages",
        KeyPlace::Bearer,
        bearer,
    )
    .await;
}

#[tokio::test]
async fn without_a_value_for_a_header_it_is_not_asked() {
    let server = OwnServer {
        headers: vec![("x-team".into(), CredentialName("gone".into()))],
        ..own_server()
    };
    let list = connect(server, Arc::default()).list_models(&mine()).await;
    assert_eq!(list.err(), Some(ModelError::SignInNeeded));
}

#[tokio::test]
async fn what_the_user_wrote_counts_most_and_a_list_of_models_least() {
    let window = |own: Option<u64>, usual: Option<u64>, entry: Value| async move {
        let fake = Arc::new(FakeProvider::giving(vec![Ok(json!([entry]))]));
        let server = OwnServer {
            window: own.map(Tokens),
            usual_window: usual.map(Tokens),
            ..own_server()
        };
        let list = KeyProvider::own_server("lab", server, fake, key());
        let list = list.list_models(&mine()).await.expect("a list");
        list.models[0].context_window.0
    };
    let told = || json!({ "id": "x", "max_model_len": 5000 });
    let untold = || json!({ "id": "x" });
    assert_eq!(window(Some(9000), Some(7000), told()).await, 9000);
    assert_eq!(window(None, Some(7000), told()).await, 5000);
    assert_eq!(window(None, Some(7000), untold()).await, 7000);
    assert_eq!(window(None, None, untold()).await, 32_000);
}

#[test]
fn it_is_asked_to_think_only_when_it_is_known_how() {
    let quiet = assumed(own_server());
    assert!(!quiet.can.think && quiet.efforts.is_empty() && quiet.can.use_tools);
    let thinks = assumed(OwnServer {
        efforts: vec![Effort::High],
        longest_reply: Some(Tokens(900)),
        ..own_server()
    });
    assert!(thinks.can.think);
    assert_eq!(
        (thinks.efforts, thinks.max_output),
        (vec![Effort::High], Tokens(900))
    );
}
