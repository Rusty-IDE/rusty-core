//! The connection to one server.

use std::{collections::HashMap, process::Stdio, time::Duration};

use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, ClientConfig, Implementation, JsonObject,
        ProtocolVersion, Tool,
    },
    service::{
        ClientInitializeError, ClientLifecycleMode, ClientServiceExt, RunningService, ServiceError,
    },
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, IntoTransport,
        StreamableHttpClientTransport, TokioChildProcess,
    },
    RoleClient,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{ChildStderr, Command},
    time::timeout,
};

use crate::protocol::{McpConnection, McpServer, Secret};

/// How long a server may take to start, and to tell its tools. A program may have to be downloaded first.
const PATIENCE: Duration = Duration::from_secs(30);

/// How to reach a server, with the values of its credentials.
pub(super) struct Settings {
    pub server: McpServer,
    pub secrets: Vec<(String, Secret)>,
}

/// A server that works. Its program ends when the last one who uses the connection drops it.
pub(super) struct Connection {
    settings: Settings,
    running: RunningService<RoleClient, ClientConfig>,
}

impl Connection {
    /// Connects, or says why that does not work. `start` makes the program, which works in the project.
    pub async fn open(
        settings: Settings,
        start: impl Fn(&str, &[String]) -> Command,
    ) -> Result<Self, String> {
        let running = match &settings.server.connection {
            McpConnection::Program { program, arguments } => {
                run_program(start(program, arguments), &settings.secrets).await?
            }
            McpConnection::Address { url } => {
                choose_encryption();
                let transport = StreamableHttpClientTransportConfig::with_uri(url.as_str())
                    .custom_headers(headers(&settings.secrets)?);
                shake_hands(StreamableHttpClientTransport::from_config(transport)).await?
            }
        };
        Ok(Self { settings, running })
    }

    /// Whether it can be used for these settings.
    ///
    /// It looks itself whether the connection broke, because a server can allow its list of tools to be remembered. Then asking
    /// for that does not show it.
    pub fn is_for(&self, wanted: &Settings) -> bool {
        let values = |settings: &Settings| -> Vec<_> {
            let secrets = settings.secrets.iter();
            secrets
                .map(|(_, value)| value.reveal().to_owned())
                .collect()
        };
        !self.running.is_transport_closed()
            && self.settings.server == wanted.server
            && values(&self.settings) == values(wanted)
    }

    pub fn server(&self) -> &McpServer {
        &self.settings.server
    }

    /// The tools it offers now.
    pub async fn tools(&self) -> Result<Vec<Tool>, String> {
        let tools = timeout(PATIENCE, self.running.list_all_tools()).await;
        tools
            .map_err(|_| too_slow())?
            .map_err(|error| error.to_string())
    }

    /// Calls a tool. Dropping this tells the server that nobody waits any more.
    pub async fn call(
        &self,
        tool: &str,
        arguments: JsonObject,
    ) -> Result<CallToolResponse, ServiceError> {
        let call = CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments);
        self.running.call_tool_once(call).await
    }
}

/// Starts a program. When it does not work, what it printed last usually says why.
async fn run_program(
    mut program: Command,
    variables: &[(String, Secret)],
) -> Result<RunningService<RoleClient, ClientConfig>, String> {
    program.envs(variables.iter().map(|(name, value)| (name, value.reveal())));
    let started = TokioChildProcess::builder(program).stderr(Stdio::piped());
    let (process, errors) = started
        .spawn()
        .map_err(|error| format!("its program does not start: {error}"))?;
    let last_words = tokio::spawn(last_words(errors));
    match shake_hands(process).await {
        Ok(running) => Ok(running),
        Err(problem) => {
            // The program is gone now, so there is nothing more to read, except when something it started still runs.
            let printed = timeout(Duration::from_secs(1), last_words).await;
            match printed {
                Ok(Ok(words)) if !words.is_empty() => {
                    Err(format!("{problem}. It said: {}", without(variables, words)))
                }
                _ => Err(problem),
            }
        }
    }
}

/// Hides the values of the variables, because the text is saved and shown. A short one, such as `1`, is no secret.
fn without(variables: &[(String, Secret)], text: String) -> String {
    let secrets = variables.iter().map(|(_, value)| value.reveal());
    let secrets = secrets.filter(|value| value.len() >= 6);
    secrets.fold(text, |text, secret| text.replace(secret, "[hidden]"))
}

/// Reads what a program prints beside its answers until it ends, so that it never waits for a reader. Gives the last lines.
async fn last_words(errors: Option<ChildStderr>) -> String {
    let mut last = Vec::new();
    if let Some(errors) = errors {
        let mut lines = BufReader::new(errors).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if last.len() == 3 {
                last.remove(0);
            }
            last.push(line.trim().chars().take(300).collect::<String>());
        }
    }
    last.join(" ")
}

/// Asks for the newest version of the protocol, and does the old greeting when the server does not know it.
async fn shake_hands<E, A>(
    transport: impl IntoTransport<RoleClient, E, A>,
) -> Result<RunningService<RoleClient, ClientConfig>, String>
where
    E: std::error::Error + Send + Sync + 'static,
{
    let newest_first = ClientLifecycleMode::Auto {
        preferred_versions: vec![ProtocolVersion::LATEST],
        legacy_version: None,
    };
    let name = Implementation::new("rusty", env!("CARGO_PKG_VERSION"));
    let me = ClientConfig::new(Default::default(), name);
    let connected = timeout(PATIENCE, me.serve_with_lifecycle(transport, newest_first)).await;
    connected.map_err(|_| too_slow())?.map_err(explained)
}

/// When both ways to connect failed, the old one says more: most servers only know that.
#[allow(clippy::wildcard_enum_match_arm, reason = "the library may add more")]
fn explained(problem: ClientInitializeError) -> String {
    match problem {
        ClientInitializeError::LegacyFallbackFailed { fallback, .. } => explained(*fallback),
        other => format!("it does not answer as expected: {other}"),
    }
}

/// The library leaves this to us. It is what the other connections of the core use, so that only one is built in.
fn choose_encryption() {
    // It fails when it was chosen before.
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
}

fn too_slow() -> String {
    format!("it did not answer within {} seconds", PATIENCE.as_secs())
}

fn headers(
    secrets: &[(String, Secret)],
) -> Result<HashMap<reqwest::header::HeaderName, reqwest::header::HeaderValue>, String> {
    let mut headers = HashMap::new();
    for (name, value) in secrets {
        // The value must not be in the text.
        let invalid = || format!("the header \"{name}\" is not valid");
        let name = name.parse().map_err(|_| invalid())?;
        headers.insert(name, value.reveal().parse().map_err(|_| invalid())?);
    }
    Ok(headers)
}
