//! Reads the chats the IDE saved before this core: one JSON file for each, in `.rusty/chats`.

use std::{
    cmp::Reverse,
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use async_trait::async_trait;
use serde::{de::IgnoredAny, Deserialize};
use sha2::{Digest, Sha256};
use tokio::task::spawn_blocking;
use uuid::Uuid;

use super::database::damaged;
use crate::{
    context::conversation::{AppSettings, ChatSummary, OldChat, OldChats, OldEntry},
    protocol::{
        ConversationId, Entry, MessagePart, Reply, ReplyPart, StopReason, StoreError, TaskItem,
        TaskState, Timestamp, Usage, UserMessage, WorkNotes,
    },
};

/// How many characters of the first message are the title of a chat.
const TITLE: usize = 80;

/// The IDE's chat files.
#[derive(Clone)]
pub struct IdeChats {
    folder: PathBuf,
    /// What the list says about each file, as long as the file does not change. Some are 16 MB, so reading all of them
    /// each time would be slow.
    known: Arc<Mutex<HashMap<PathBuf, (SystemTime, ChatSummary)>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    messages: Vec<Maybe<Message>>,
    saved_at: Option<Maybe<Timestamp>>,
    todos: Option<Vec<Maybe<Todo>>>,
}

/// One piece that cannot be read must not cost the user the whole chat.
#[derive(Deserialize)]
#[serde(untagged)]
enum Maybe<T> {
    Good(T),
    Unreadable(IgnoredAny),
}

impl<T> Maybe<T> {
    fn good(self) -> Option<T> {
        match self {
            Self::Good(value) => Some(value),
            Self::Unreadable(_) => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    role: String,
    content: String,
    timestamp: Option<Maybe<Timestamp>>,
    pinned: Option<Maybe<bool>>,
    /// The text of attached files.
    attachment_context: Option<String>,
}

#[derive(Deserialize)]
struct Todo {
    content: String,
    status: String,
}

impl IdeChats {
    /// The chats in this folder.
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            known: Arc::default(),
        }
    }

    async fn reading<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Self) -> io::Result<T> + Send + 'static,
    ) -> Result<T, StoreError> {
        let chats = self.clone();
        let done = spawn_blocking(move || work(&chats)).await;
        done.map_err(|error| StoreError::Unavailable(error.to_string()))?
            .map_err(|error| StoreError::Unavailable(error.to_string()))
    }

    fn files(&self) -> io::Result<Vec<PathBuf>> {
        let found = match fs::read_dir(&self.folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            found => found?,
        };
        let paths = found.map(|file| file.map(|file| file.path()));
        let paths: Vec<_> = paths.collect::<Result<_, _>>()?;
        let is_chat = |path: &PathBuf| path.extension().is_some_and(|end| end == "json");
        Ok(paths.into_iter().filter(is_chat).collect())
    }

    fn file_of(&self, conversation: ConversationId) -> io::Result<Option<PathBuf>> {
        let mut files = self.files()?.into_iter();
        Ok(files.find(|file| id_of(file) == conversation))
    }

    fn summary(&self, file: &Path) -> io::Result<ChatSummary> {
        let changed = fs::metadata(file)?.modified()?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, summary)) = known.get(file).filter(|(at, _)| *at == changed) {
            return Ok(summary.clone());
        }
        let summary = summarise(file, &fs::read(file)?, changed.into());
        known.insert(file.into(), (changed, summary.clone()));
        Ok(summary)
    }
}

#[async_trait]
impl OldChats for IdeChats {
    async fn list(&self) -> Result<Vec<ChatSummary>, StoreError> {
        self.reading(|chats| {
            let files = chats.files()?;
            let list = files.iter().map(|file| chats.summary(file));
            let mut list: Vec<_> = list.collect::<Result<_, _>>()?;
            list.sort_by_key(|chat| Reverse(chat.last_used));
            Ok(list)
        })
        .await
    }

    async fn convert(&self, conversation: ConversationId) -> Result<Option<OldChat>, StoreError> {
        let read = move |chats: &Self| match chats.file_of(conversation)? {
            Some(file) => Ok(Some((fs::metadata(&file)?.modified()?, fs::read(&file)?))),
            None => Ok(None),
        };
        match self.reading(read).await? {
            Some((changed, text)) => convert(&text, changed.into()).map(Some),
            None => Ok(None),
        }
    }

    async fn delete(&self, conversation: ConversationId) -> Result<(), StoreError> {
        let delete = move |chats: &Self| match chats.file_of(conversation)? {
            Some(file) => fs::remove_file(file),
            None => Ok(()),
        };
        self.reading(delete).await
    }
}

/// Always the same for a file, because it is made from its name.
fn id_of(file: &Path) -> ConversationId {
    let name = file.file_name().unwrap_or_default();
    let hash = Sha256::digest(name.as_encoded_bytes());
    ConversationId(Uuid::from_u128(
        hash.iter()
            .take(16)
            .fold(0, |id, byte| (id << 8) | u128::from(*byte)),
    ))
}

/// A file that cannot be read is listed too, so that the user knows about it.
fn summarise(file: &Path, text: &[u8], changed: Timestamp) -> ChatSummary {
    let conversation = id_of(file);
    let Ok(chat) = serde_json::from_slice::<File>(text) else {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        return ChatSummary {
            conversation,
            title: format!("Cannot be read: {name}"),
            last_used: changed,
            messages: 0,
            pinned: false,
        };
    };
    let last_used = chat.saved_at.and_then(Maybe::good).unwrap_or(changed);
    let messages = chat.messages.into_iter().filter_map(message);
    let mut messages = messages.filter(|message| message.role == "user").peekable();
    let title = messages
        .peek()
        .map(|message| message.content.chars().take(TITLE).collect());
    ChatSummary {
        conversation,
        title: title.unwrap_or_default(),
        last_used,
        messages: messages.count() as u64,
        pinned: false,
    }
}

fn message(maybe: Maybe<Message>) -> Option<Message> {
    maybe
        .good()
        .filter(|message| !message.content.trim().is_empty())
}

fn convert(text: &[u8], changed: Timestamp) -> Result<OldChat, StoreError> {
    let chat: File = serde_json::from_slice(text).map_err(damaged)?;
    let mut settings: serde_json::Value = serde_json::from_slice(text).map_err(damaged)?;
    if let Some(fields) = settings.as_object_mut() {
        fields.remove("messages");
    }
    let last = chat.saved_at.and_then(Maybe::good).unwrap_or(changed);
    let messages = chat.messages.into_iter().filter_map(message);
    let mut entries: Vec<_> = messages
        .filter_map(|message| entry(message, last))
        .collect();
    let tasks: Vec<_> = chat
        .todos
        .unwrap_or_default()
        .into_iter()
        .filter_map(Maybe::good)
        .map(task)
        .collect();
    if !tasks.is_empty() {
        entries.push(OldEntry {
            at: last,
            entry: Entry::CarriedOver(Box::new(WorkNotes {
                tasks,
                ..WorkNotes::default()
            })),
            pinned: false,
        });
    }
    Ok(OldChat {
        entries,
        app_settings: Some(AppSettings(settings)),
    })
}

/// What the user and the agent said. Everything else in the file was a log for people.
fn entry(message: Message, last: Timestamp) -> Option<OldEntry> {
    let entry = match message.role.as_str() {
        "user" => {
            let texts = [Some(message.content), message.attachment_context];
            let parts = texts.into_iter().flatten().map(MessagePart::Text);
            Entry::User(UserMessage {
                parts: parts.collect(),
            })
        }
        "assistant" => Entry::Reply(Reply {
            parts: vec![ReplyPart::Text(message.content)],
            stop: StopReason::Finished,
            usage: Usage::default(),
            keep: None,
        }),
        _ => return None,
    };
    Some(OldEntry {
        at: message.timestamp.and_then(Maybe::good).unwrap_or(last),
        entry,
        pinned: message.pinned.and_then(Maybe::good) == Some(true),
    })
}

fn task(todo: Todo) -> TaskItem {
    TaskItem {
        text: todo.content,
        state: match todo.status.as_str() {
            "in_progress" => TaskState::Started,
            "completed" => TaskState::Done,
            "cancelled" => TaskState::Cancelled,
            _ => TaskState::Open,
        },
    }
}
