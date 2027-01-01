//! Sends requests to an app on this computer.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use reqwest::{
    header::{HeaderMap, CONTENT_TYPE},
    redirect::Policy,
    Client, Method, Response,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::{
    protocol::{Command, RunScope, WorkspacePath},
    tools::built_in::running::{shown_text, KeptOutputs},
};

/// How long an answer may take.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// How much of an answer is read, in bytes. A stream can go on for ever.
const MOST_BYTES: usize = 2 * 1024 * 1024;

/// The headers that say something about the app and not about the transport.
const SHOWN: [&str; 4] = ["content-type", "location", "set-cookie", "www-authenticate"];

/// One request.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppRequest {
    /// `GET` when left out.
    #[serde(default)]
    method: HttpMethod,
    /// The path and what follows it, such as `/users?page=2`.
    path: String,
    /// Such as `Authorization` or `Cookie`.
    #[serde(default)]
    headers: BTreeMap<String, String>,
    /// The text to send. JSON gets its content type by itself.
    body: Option<String>,
}

/// What to do with the address.
#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
enum HttpMethod {
    #[default]
    #[serde(alias = "get")]
    Get,
    #[serde(alias = "head")]
    Head,
    #[serde(alias = "post")]
    Post,
    #[serde(alias = "put")]
    Put,
    #[serde(alias = "patch")]
    Patch,
    #[serde(alias = "delete")]
    Delete,
    #[serde(alias = "options")]
    Options,
}

impl From<HttpMethod> for Method {
    fn from(method: HttpMethod) -> Self {
        match method {
            HttpMethod::Get => Self::GET,
            HttpMethod::Head => Self::HEAD,
            HttpMethod::Post => Self::POST,
            HttpMethod::Put => Self::PUT,
            HttpMethod::Patch => Self::PATCH,
            HttpMethod::Delete => Self::DELETE,
            HttpMethod::Options => Self::OPTIONS,
        }
    }
}

/// A client that only goes where it is told: no proxy, and no address the app sends it to.
pub fn client() -> Result<Client, String> {
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(LONGEST_WAIT);
    client.build().map_err(|error| error.to_string())
}

/// What came back for a request.
pub struct Reply {
    /// For the model.
    pub text: String,
    /// Whether the app answered, and not with an error of its own. Refusing a wrong request is right.
    pub app_works: bool,
}

impl AppRequest {
    /// Sends it, and writes down the answer for the model. A request that fails is an answer too.
    pub async fn send(
        &self,
        client: &Client,
        port: u16,
        outputs: &KeptOutputs,
        scope: &RunScope,
    ) -> Reply {
        let method = Method::from(self.method);
        let title = format!("{method} /{}", self.path.trim_start_matches('/'));
        let began = Instant::now();
        let answer = match self.answer(client, method, port).await {
            Ok(answer) => answer,
            Err(error) => {
                return Reply {
                    text: format!("{title}: no answer. {}", cause(&error)),
                    app_works: false,
                }
            }
        };
        let app_works = !answer.status().is_server_error();
        let about = format!(
            "{title}: {} ({} ms)",
            answer.status(),
            began.elapsed().as_millis()
        );
        let headers = shown(answer.headers());
        let body = match text_of(answer).await {
            Ok(text) => shown_text(&as_command(&title), &text, outputs, scope),
            Err(why) => format!("[{why}]"),
        };
        let parts = [about, headers, body];
        let parts = parts.into_iter().filter(|part| !part.is_empty());
        Reply {
            text: parts.collect::<Vec<_>>().join("\n"),
            app_works,
        }
    }

    async fn answer(
        &self,
        client: &Client,
        method: Method,
        port: u16,
    ) -> Result<Response, reqwest::Error> {
        let address = format!(
            "http://localhost:{port}/{}",
            self.path.trim_start_matches('/')
        );
        let mut request = client.request(method, address);
        let is_json = |body: &String| serde_json::from_str::<Value>(body).is_ok();
        let names_type = self
            .headers
            .keys()
            .any(|name| name.eq_ignore_ascii_case(CONTENT_TYPE.as_str()));
        if !names_type && self.body.as_ref().is_some_and(is_json) {
            request = request.header(CONTENT_TYPE, "application/json");
        }
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        if let Some(body) = &self.body {
            request = request.body(body.clone());
        }
        request.send().await
    }
}

fn shown(headers: &HeaderMap) -> String {
    let lines = headers
        .iter()
        .filter(|(name, _)| SHOWN.contains(&name.as_str()))
        .map(|(name, value)| format!("{name}: {}", String::from_utf8_lossy(value.as_bytes())));
    lines.collect::<Vec<_>>().join("\n")
}

/// The body, or why it cannot be shown. What arrived before the connection broke or the time was up is shown too.
async fn text_of(mut answer: Response) -> Result<String, String> {
    let mut body = Vec::new();
    let mut end = "";
    loop {
        match answer.chunk().await {
            Ok(Some(piece)) => body.extend_from_slice(&piece),
            Ok(None) => break,
            Err(_) => {
                end = "\n[the answer broke off here, or went on for too long]";
                break;
            }
        }
        if body.len() > MOST_BYTES {
            end = "\n[there is more]";
            break;
        }
    }
    let size = body.len();
    match String::from_utf8(body) {
        Ok(text) if !text.contains('\0') => Ok(text + end),
        Ok(_) | Err(_) => Err(format!("{size} bytes that are no text")),
    }
}

/// How a long answer is named when it is kept.
fn as_command(title: &str) -> Command {
    Command {
        program: title.into(),
        arguments: Vec::new(),
        folder: WorkspacePath::default(),
        limits: None,
    }
}

/// The innermost reason, because the outer ones only repeat the address.
fn cause(error: &reqwest::Error) -> String {
    let mut cause: &dyn std::error::Error = error;
    while let Some(inner) = cause.source() {
        cause = inner;
    }
    cause.to_string()
}
