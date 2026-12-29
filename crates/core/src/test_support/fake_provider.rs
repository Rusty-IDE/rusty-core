//! A provider that answers what a test wrote down.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, PoisonError},
};

use async_trait::async_trait;
use serde_json::Value;

use crate::{
    models::{AuthHeaders, Transport, WireFailure, WireFrame, WireFrames, WireRequest},
    protocol::{CredentialError, CredentialName, Credentials, RunScope, Secret},
};

/// One answer: frames, and maybe a failure after them.
pub type Recorded = Vec<Result<String, WireFailure>>;

/// Gives its answers in order and remembers what it was asked.
#[derive(Default)]
pub struct FakeProvider {
    /// Answers to `send`.
    pub answers: Mutex<VecDeque<Result<Recorded, WireFailure>>>,
    /// Answers to `fetch` and `exchange`.
    pub values: Mutex<VecDeque<Result<Value, WireFailure>>>,
    /// Every request.
    pub asked: Mutex<Vec<WireRequest>>,
    /// The headers of the last sign-in.
    pub signed: Mutex<Vec<(String, String)>>,
    /// The forms of every exchange.
    pub forms: Mutex<Vec<HashMap<String, String>>>,
    /// Where they were sent.
    pub exchanged: Mutex<Vec<String>>,
}

/// Locks it, also after another test thread panicked.
pub fn locked<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeProvider {
    /// Answers each `send` with one of these.
    pub fn answering(answers: Vec<Result<Recorded, WireFailure>>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            ..Self::default()
        }
    }

    /// Answers each `fetch` and `exchange` with one of these.
    pub fn giving(values: Vec<Result<Value, WireFailure>>) -> Self {
        Self {
            values: Mutex::new(values.into()),
            ..Self::default()
        }
    }

    /// The body of a request.
    pub fn body(&self, request: usize) -> Value {
        locked(&self.asked)[request].body.clone().expect("a body")
    }

    fn remember(&self, request: WireRequest, auth: &AuthHeaders) {
        locked(&self.asked).push(request);
        let shown = |(name, value): &(String, Secret)| (name.clone(), value.reveal().to_owned());
        *locked(&self.signed) = auth.headers.iter().map(shown).collect();
    }

    fn value(&self) -> Result<Value, WireFailure> {
        locked(&self.values).pop_front().expect("one more answer")
    }
}

/// A failure with this status and body.
pub fn status(status: u16, body: &str) -> WireFailure {
    WireFailure::Status {
        status,
        retry_after: None,
        body: body.into(),
    }
}

#[async_trait]
impl Transport for FakeProvider {
    async fn send(
        &self,
        request: WireRequest,
        auth: &AuthHeaders,
        _scope: &RunScope,
    ) -> Result<Box<dyn WireFrames>, WireFailure> {
        self.remember(request, auth);
        let answer = locked(&self.answers).pop_front().expect("one more answer");
        Ok(Box::new(Frames(answer?.into())))
    }

    async fn fetch(&self, request: WireRequest, auth: &AuthHeaders) -> Result<Value, WireFailure> {
        self.remember(request, auth);
        self.value()
    }

    async fn exchange(
        &self,
        url: &str,
        form: Vec<(String, Secret)>,
    ) -> Result<Secret, WireFailure> {
        locked(&self.exchanged).push(url.into());
        let form = form.into_iter();
        let form = form.map(|(name, value)| (name, value.reveal().to_owned()));
        locked(&self.forms).push(form.collect());
        // Others get their turn, as with a real network.
        tokio::task::yield_now().await;
        self.value().map(|value| Secret::new(value.to_string()))
    }
}

struct Frames(VecDeque<Result<String, WireFailure>>);

#[async_trait]
impl WireFrames for Frames {
    async fn next(&mut self) -> Option<Result<WireFrame, WireFailure>> {
        let frame = self.0.pop_front()?;
        Some(frame.map(|data| WireFrame { event: None, data }))
    }
}

/// One credential, kept in memory.
pub struct FakeCredentials(pub Mutex<Result<String, CredentialError>>);

impl FakeCredentials {
    /// Holds this secret.
    pub fn holding(secret: &str) -> Self {
        Self(Mutex::new(Ok(secret.into())))
    }
}

#[async_trait]
impl Credentials for FakeCredentials {
    async fn get(&self, _name: &CredentialName) -> Result<Secret, CredentialError> {
        locked(&self.0).clone().map(Secret::new)
    }

    async fn replace(&self, _name: &CredentialName, secret: Secret) -> Result<(), CredentialError> {
        *locked(&self.0) = Ok(secret.reveal().to_owned());
        Ok(())
    }
}

/// A store that can be read but not written.
pub struct ReadOnly(pub FakeCredentials);

#[async_trait]
impl Credentials for ReadOnly {
    async fn get(&self, name: &CredentialName) -> Result<Secret, CredentialError> {
        self.0.get(name).await
    }

    async fn replace(&self, _: &CredentialName, _: Secret) -> Result<(), CredentialError> {
        Err(CredentialError::Unavailable("full".into()))
    }
}
