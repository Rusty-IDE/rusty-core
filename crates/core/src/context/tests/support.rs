//! A conversation to test with.

use std::sync::Arc;

use serde_json::json;
use uuid::Uuid;

use crate::{
    context::{
        conversation::{ChatKind, ConversationStore, Pin, StoredConversation},
        parts::Texts,
        Chat, Contexts, OpenChat,
    },
    protocol::{
        Abilities, BuiltInput, CallId, ContextError, ContextName, ContextSelection,
        ConversationContext, ConversationId, Entry, EntryNumber, Fact, FilePart, FileVersion,
        HistoryItem, InputRequest, MessagePart, Mode, Model, ModelInfo, Origin, Reply, ReplyPart,
        ReplySettings, RunId, RunSkills, SavedEntry, Skill, SkillName, StopReason, Tokens, TooLong,
        ToolArguments, ToolCallRequest, ToolOutcome, ToolSpec, Usage, UserMessage,
    },
    storage::Database,
    test_support::{fake_model::FakeModel, model, path, run_scope, Watch},
};

pub const CHAT: ConversationId = ConversationId(Uuid::from_u128(2));

/// A chat with a model whose window has this size.
pub struct Talk {
    pub store: Arc<Database>,
    pub contexts: Arc<Contexts>,
    pub chat: Chat,
    pub summariser: Arc<FakeModel>,
    pub selection: ContextSelection,
    pub info: ModelInfo,
    pub too_long: Option<TooLong>,
    pub tools: Vec<ToolSpec>,
}

impl Talk {
    pub async fn new(window: u64, summariser: Arc<FakeModel>) -> Self {
        let store = Arc::new(Watch::database().0);
        let texts = Texts::new(Vec::new()).expect("our own texts are right");
        let contexts = Arc::new(Contexts::new(store.clone(), texts));
        let selection = ContextSelection {
            name: ContextName("main".into()),
            skills: None,
            parts: Vec::new(),
        };
        let open = open_chat(selection.clone(), summariser.clone());
        let chat = contexts.open(open).await.expect("memory works");
        let mut info = summariser.info().clone();
        info.context_window = Tokens(window);
        info.max_output = Tokens(100);
        info.can = Abilities::default();
        Self {
            store,
            contexts,
            chat,
            summariser,
            selection,
            info,
            too_long: None,
            tools: Vec::new(),
        }
    }

    /// Opens the chat again, as the next run does.
    pub async fn reopen(&mut self) {
        let open = open_chat(self.selection.clone(), self.summariser.clone());
        self.chat = self.contexts.open(open).await.expect("memory works");
    }

    pub async fn add(&mut self, entry: Entry) {
        self.chat.record(entry).await.expect("memory works");
    }

    pub async fn add_all(&mut self, entries: impl IntoIterator<Item = Entry>) {
        for entry in entries {
            self.add(entry).await;
        }
    }

    pub async fn pin(&self, number: u64) {
        let pinned = self.store.set_pin(CHAT, EntryNumber(number), Pin::Pinned);
        pinned.await.expect("memory works");
    }

    pub async fn try_next(&mut self) -> Result<BuiltInput, ContextError> {
        let request = InputRequest {
            model: &model(),
            info: &self.info,
            too_long: self.too_long,
            tools: &self.tools,
            settings: ReplySettings::default(),
        };
        self.chat.next_input(request, &run_scope()).await
    }

    pub async fn next(&mut self) -> BuiltInput {
        self.try_next().await.expect("it fits")
    }

    pub async fn saved(&self) -> Vec<SavedEntry> {
        self.store_now().await.entries
    }

    pub async fn store_now(&self) -> StoredConversation {
        self.store.load(CHAT).await.expect("memory works")
    }
}

fn open_chat(selection: ContextSelection, summariser: Arc<FakeModel>) -> OpenChat {
    OpenChat {
        conversation: CHAT,
        kind: ChatKind::User,
        run: RunId(Uuid::from_u128(1)),
        selection,
        mode: Mode::Execute,
        summariser,
    }
}

pub fn user(text: &str) -> Entry {
    Entry::User(UserMessage {
        parts: vec![MessagePart::Text(text.into())],
    })
}

fn reply(parts: Vec<ReplyPart>) -> Entry {
    Entry::Reply(Reply {
        parts,
        stop: StopReason::Finished,
        usage: Usage::default(),
        keep: None,
    })
}

pub fn says(text: &str) -> Entry {
    reply(vec![ReplyPart::Text(text.into())])
}

/// A reply, and the size of its input as the provider says it.
pub fn says_after(text: &str, input: u64) -> Entry {
    let Entry::Reply(mut reply) = says(text) else {
        unreachable!("it is a reply")
    };
    reply.usage.input = Some(Tokens(input));
    Entry::Reply(reply)
}

pub fn calls(names: &[&str]) -> Entry {
    let call = |name: &&str| {
        ReplyPart::ToolCall(ToolCallRequest {
            call: CallId((*name).into()),
            name: "read_file".into(),
            arguments: ToolArguments::Json(json!({ "path": name })),
        })
    };
    reply(names.iter().map(call).collect())
}

pub fn result(call: &str, text: &str, facts: Vec<Fact>) -> Entry {
    Entry::ToolResult {
        call: CallId(call.into()),
        outcome: ToolOutcome::Done {
            text: text.into(),
            facts,
        },
    }
}

pub fn read(file: &str, part: FilePart) -> Fact {
    Fact::FileRead {
        path: path(file),
        version: FileVersion("1".into()),
        part,
    }
}

/// What the model reads of the history, one text for each item.
pub fn texts(built: &BuiltInput) -> Vec<String> {
    let text = |item: &HistoryItem| match item {
        HistoryItem::Summary(text) => format!("summary: {text}"),
        HistoryItem::Entry(Entry::User(message)) => {
            let MessagePart::Text(text) = &message.parts[0];
            format!("user: {text}")
        }
        HistoryItem::Entry(Entry::Reply(reply)) => {
            let calls = reply.tool_calls();
            let calls: Vec<_> = calls.iter().map(|call| call.call.0.as_str()).collect();
            format!("agent: {}{}", reply.text(), calls.join(","))
        }
        HistoryItem::Entry(Entry::ToolResult { call, outcome }) => {
            let text = match outcome {
                ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
                ToolOutcome::Stopped { .. } => "stopped",
            };
            format!("{}: {text}", call.0)
        }
        HistoryItem::Entry(Entry::Advice(note)) => {
            format!("note: {}", note.text)
        }
        HistoryItem::Entry(other) => panic!("a model must not get this: {other:?}"),
    };
    built.input.history.iter().map(text).collect()
}

/// A long text that begins with a word.
pub fn long(word: &str, characters: usize) -> String {
    format!("{word} {}", "x".repeat(characters))
}

/// The user chose the first one, and the second one is open.
pub fn skills(chosen: &str, open: &str) -> RunSkills {
    RunSkills {
        chosen: Skill {
            name: SkillName(chosen.into()),
            description: String::new(),
            text: format!("How to {chosen}."),
            tools: Vec::new(),
            origin: Origin::BuiltIn,
        },
        open: SkillName(open.into()),
        tools: Vec::new(),
    }
}

/// The model opened a skill.
pub fn opened(call: &str, skill: &str, text: &str) -> Entry {
    let skill = SkillName(skill.into());
    result(
        call,
        text,
        vec![Fact::SkillOpened {
            skill,
            tools: Vec::new(),
        }],
    )
}
