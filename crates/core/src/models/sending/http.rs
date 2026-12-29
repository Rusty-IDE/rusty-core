//! Sends requests over the network.

use std::{collections::VecDeque, future::Future, sync::Arc, time::Duration};

use async_trait::async_trait;
use reqwest::{
    header::{HeaderMap, ACCEPT},
    redirect::Policy,
    Client, RequestBuilder, Response,
};
use rustls::{pki_types::CertificateDer, ClientConfig};
use rustls_platform_verifier::Verifier;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use super::event_lines::EventLines;
use crate::{
    models::{AuthHeaders, Transport, WireFailure, WireFrame, WireFrames, WireRequest},
    protocol::{RunScope, Secret},
};

/// A provider may let a request wait, or think, before it says anything.
const FIRST_PIECE: Duration = Duration::from_secs(180);

/// The same for a server that may load the model first.
const SLOW_FIRST_PIECE: Duration = Duration::from_secs(600);

/// The longest silence once it answers.
const NEXT_PIECE: Duration = Duration::from_secs(120);

/// How long a request may take that belongs to no run.
const SHORT_REQUEST: Duration = Duration::from_secs(30);

/// The real network.
pub struct Http {
    client: Client,
}

impl Http {
    /// Fails when the system has no working encryption.
    pub fn new() -> Result<Self, WireFailure> {
        Self::trusting(None)
    }

    /// Trusts what the computer trusts, so also a certificate that a company added to it. `more` is one that only a test
    /// knows.
    pub(super) fn trusting(more: Option<CertificateDer<'static>>) -> Result<Self, WireFailure> {
        let client = Client::builder()
            .use_preconfigured_tls(encryption(more)?)
            .redirect(Policy::none())
            .connect_timeout(SHORT_REQUEST);
        let client = client.build().map_err(|error| failure(&error))?;
        Ok(Self { client })
    }

    fn prepare(&self, request: &WireRequest, auth: &AuthHeaders) -> RequestBuilder {
        let mut prepared = match &request.body {
            Some(body) => self.client.post(&request.url).json(body),
            None => self.client.get(&request.url),
        };
        for (name, value) in &request.headers {
            prepared = prepared.header(name, value);
        }
        for (name, value) in &auth.headers {
            prepared = prepared.header(name, value.reveal());
        }
        prepared
    }
}

#[async_trait]
impl Transport for Http {
    async fn send(
        &self,
        request: WireRequest,
        auth: &AuthHeaders,
        scope: &RunScope,
    ) -> Result<Box<dyn WireFrames>, WireFailure> {
        let limit = if request.starts_slowly {
            SLOW_FIRST_PIECE
        } else {
            FIRST_PIECE
        };
        let sent = async { answer(self.prepare(&request, auth)).await };
        let response = within(limit, &scope.cancel, sent).await?;
        Ok(Box::new(Frames {
            response,
            lines: EventLines::default(),
            ready: VecDeque::new(),
            limit,
            cancel: scope.cancel.clone(),
        }))
    }

    async fn fetch(
        &self,
        request: WireRequest,
        auth: &AuthHeaders,
    ) -> Result<serde_json::Value, WireFailure> {
        let whole = async {
            let response = answer(self.prepare(&request, auth)).await?;
            response.json().await.map_err(|error| failure(&error))
        };
        within(SHORT_REQUEST, &CancellationToken::new(), whole).await
    }

    async fn exchange(
        &self,
        url: &str,
        form: Vec<(String, Secret)>,
    ) -> Result<Secret, WireFailure> {
        let fields: Vec<_> = form
            .iter()
            .map(|(name, value)| (name.as_str(), value.reveal()))
            .collect();
        let whole = async {
            let response = answer(
                self.client
                    .post(url)
                    .header(ACCEPT, "application/json")
                    .form(&fields),
            )
            .await?;
            let text = response.text().await.map_err(|error| failure(&error))?;
            Ok(Secret::new(text))
        };
        let answered = within(SHORT_REQUEST, &CancellationToken::new(), whole).await;
        answered.map_err(WireFailure::without_body)
    }
}

struct Frames {
    response: Response,
    lines: EventLines,
    ready: VecDeque<WireFrame>,
    limit: Duration,
    cancel: CancellationToken,
}

#[async_trait]
impl WireFrames for Frames {
    async fn next(&mut self) -> Option<Result<WireFrame, WireFailure>> {
        loop {
            if let Some(frame) = self.ready.pop_front() {
                return Some(Ok(frame));
            }
            let piece = async {
                let piece = self.response.chunk().await;
                piece.map_err(|error| failure(&error))
            };
            match within(self.limit, &self.cancel, piece).await {
                Ok(Some(bytes)) => self.ready.extend(self.lines.read(&bytes)),
                Ok(None) => return self.lines.rest().map(Ok),
                Err(failure) => return Some(Err(failure)),
            }
            self.limit = NEXT_PIECE;
        }
    }
}

/// Checks certificates in the way of the computer.
fn encryption(more: Option<CertificateDer<'static>>) -> Result<ClientConfig, WireFailure> {
    let failed = |error: rustls::Error| WireFailure::Connection(error.to_string());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Verifier::new_with_extra_roots(more, provider.clone()).map_err(failed)?;
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(failed)?;
    Ok(config
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth())
}

/// Sends it, and makes a failure of every status that is not a success.
async fn answer(request: RequestBuilder) -> Result<Response, WireFailure> {
    let response = request.send().await.map_err(|error| failure(&error))?;
    if response.status().is_success() {
        return Ok(response);
    }
    Err(WireFailure::Status {
        status: response.status().as_u16(),
        retry_after: retry_after(response.headers()),
        body: response.text().await.unwrap_or_default(),
    })
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let number = |name| headers.get(name)?.to_str().ok()?.trim().parse().ok();
    let exact = number("retry-after-ms").map(Duration::from_millis);
    exact.or_else(|| number("retry-after").map(Duration::from_secs))
}

/// The address is left out, because a provider may take a key in it.
fn failure(error: &reqwest::Error) -> WireFailure {
    if error.is_timeout() {
        return WireFailure::TimedOut;
    }
    let mut text = String::from("the provider cannot be reached");
    let mut cause: Option<&dyn std::error::Error> = std::error::Error::source(error);
    while let Some(deeper) = cause {
        text = deeper.to_string();
        cause = deeper.source();
    }
    WireFailure::Connection(text)
}

async fn within<T>(
    limit: Duration,
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T, WireFailure>> + Send,
) -> Result<T, WireFailure> {
    tokio::select! {
        () = cancel.cancelled() => Err(WireFailure::Cancelled),
        done = timeout(limit, work) => done.unwrap_or(Err(WireFailure::TimedOut)),
    }
}
