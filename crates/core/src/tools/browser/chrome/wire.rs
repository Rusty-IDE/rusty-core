//! Sends commands to Chrome, and hears its answers and what happens.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    time::Duration,
};

use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::timeout,
};

use crate::tools::BrowserError;

/// How long Chrome may take to answer. Only a page that hangs takes this long.
const LONGEST_ANSWER: Duration = Duration::from_secs(30);

/// How many commands may wait to be written. Whoever sends another one waits too.
const WAITING: usize = 64;

/// Something Chrome tells by itself.
#[derive(Debug)]
pub struct Happened {
    pub event: String,
    pub about: Value,
    /// The page it is about. `None` when it is about the browser.
    pub session: Option<String>,
}

/// A command whose answer does not matter.
#[derive(Debug, PartialEq)]
pub struct Reaction {
    pub command: &'static str,
    pub with: Value,
    pub session: Option<String>,
}

/// What Chrome answers about a page that is gone. On a Mac it goes on without a window, so this is how a closed one is noticed.
const PAGE_IS_GONE: i64 = -32_001;

/// The event with which Chrome tells that a page is gone.
pub const DETACHED: &str = "Target.detachedFromTarget";

/// Who waits for an answer.
struct Asked {
    answer: oneshot::Sender<Result<Value, BrowserError>>,
    session: Option<String>,
}

type Waiting = Arc<Mutex<HashMap<u64, Asked>>>;

/// The connection. Chrome ends when this is dropped.
pub struct Wire {
    to_chrome: mpsc::Sender<Vec<u8>>,
    waiting: Waiting,
    next: Arc<AtomicU64>,
    /// Reads and writes until this is dropped.
    _tasks: JoinSet<()>,
}

impl Wire {
    /// Talks over these pipes. `hear` is called with everything that happens, in order, and says what to do about it.
    pub fn new(
        output: impl AsyncRead + Unpin + Send + 'static,
        input: impl AsyncWrite + Unpin + Send + 'static,
        hear: impl Fn(Happened) -> Vec<Reaction> + Send + 'static,
    ) -> Self {
        let (to_chrome, commands) = mpsc::channel(WAITING);
        let (waiting, next) = (Waiting::default(), Arc::new(AtomicU64::new(1)));
        let mut tasks = JoinSet::new();
        tasks.spawn(write(input, commands));
        let (answers, numbers, reactions) = (waiting.clone(), next.clone(), to_chrome.clone());
        tasks.spawn(async move {
            let mut output = BufReader::new(output);
            while let Some(message) = read(&mut output).await {
                for reaction in take(message, &answers, &hear) {
                    let number = numbers.fetch_add(1, Ordering::Relaxed);
                    let Reaction {
                        command,
                        with,
                        session,
                    } = reaction;
                    let text = written(number, command, &with, session.as_deref());
                    // It fails only when Chrome is gone, and then the next read ends this.
                    reactions.send(text).await.ok();
                }
            }
            // Nothing more happens, and whoever still waits for an answer hears that there will be none.
            drop(hear);
            lock(&answers).clear();
            reactions.closed().await;
        });
        Self {
            to_chrome,
            waiting,
            next,
            _tasks: tasks,
        }
    }

    /// Sends a command and waits for the answer.
    pub async fn ask(
        &self,
        command: &str,
        with: Value,
        session: Option<&str>,
    ) -> Result<Value, BrowserError> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = oneshot::channel();
        let asked = Asked {
            answer,
            session: session.map(str::to_owned),
        };
        lock(&self.waiting).insert(number, asked);
        let text = written(number, command, &with, session);
        let exchange = async {
            self.to_chrome.send(text).await.ok()?;
            answered.await.ok()
        };
        let answer = timeout(LONGEST_ANSWER, exchange).await;
        lock(&self.waiting).remove(&number);
        match answer {
            Ok(Some(answer)) => answer,
            Ok(None) => Err(BrowserError::NoPage),
            Err(_) => Err(BrowserError::Failed(
                "The page does not answer. A script of it may be running without an end.".into(),
            )),
        }
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn written(number: u64, command: &str, with: &Value, session: Option<&str>) -> Vec<u8> {
    let mut message = json!({ "id": number, "method": command, "params": with });
    if let Some(session) = session {
        message["sessionId"] = session.into();
    }
    let mut text = message.to_string().into_bytes();
    text.push(0);
    text
}

async fn write(mut input: impl AsyncWrite + Unpin, mut commands: mpsc::Receiver<Vec<u8>>) {
    while let Some(command) = commands.recv().await {
        if input.write_all(&command).await.is_err() || input.flush().await.is_err() {
            return;
        }
    }
}

/// The next message. `None` when Chrome is gone.
async fn read(output: &mut (impl AsyncBufReadExt + Unpin)) -> Option<Value> {
    let mut text = Vec::new();
    let size = output.read_until(0, &mut text).await.ok()?;
    if size == 0 || text.pop() != Some(0) {
        return None;
    }
    // Chrome writes only JSON. Anything else says nothing, and is no reason to stop.
    Some(serde_json::from_slice(&text).unwrap_or_default())
}

fn answer(message: &mut Value) -> Result<Value, BrowserError> {
    let error = &message["error"];
    match error["message"].as_str() {
        Some(_) if error["code"] == PAGE_IS_GONE => Err(BrowserError::NoPage),
        Some(why) => Err(BrowserError::Failed(why.to_owned())),
        None => Ok(message["result"].take()),
    }
}

/// Hands an answer to who waits for it, and anything else to `hear`.
fn take(
    mut message: Value,
    waiting: &Waiting,
    hear: &impl Fn(Happened) -> Vec<Reaction>,
) -> Vec<Reaction> {
    if let Some(number) = message["id"].as_u64() {
        if let Some(who) = lock(waiting).remove(&number) {
            // They may have stopped waiting.
            who.answer.send(answer(&mut message)).ok();
        }
        return Vec::new();
    }
    let Some(event) = message["method"].as_str().map(str::to_owned) else {
        return Vec::new();
    };
    if event == DETACHED {
        // Its commands are never answered any more.
        let gone = message["params"]["sessionId"].as_str();
        lock(waiting).retain(|_, asked| gone.is_none() || asked.session.as_deref() != gone);
    }
    hear(Happened {
        event,
        about: message["params"].take(),
        session: message["sessionId"].as_str().map(str::to_owned),
    })
}
