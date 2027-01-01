//! One conversation, and what the model sees of it.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    compaction::{new_milestone, shorten, Compaction, Limits, Shortened},
    compose::{build_report, compaction_report, size_of_history, FixedParts, LearnedWindows},
    conversation::{is_undone, ChatKind, ConversationStore, Seen, StoredConversation, View},
    parts::Texts,
};
use crate::protocol::{
    AskedBy, BuiltInput, CompactionMethod, CompactionReport, ContextError, ContextSelection,
    ConversationContext, ConversationId, Entry, InputRequest, LiveEvent, Mode, Model, ModelInfo,
    ModelInput, ReplySettings, RunId, RunScope, Tokens, Usage, UserMessage, WaitingFor,
};

/// The conversation is shortened when the input fills this much of the window, in percent.
const FULL: u64 = 80;
/// It is then made this small, so that it does not happen again soon.
const ENOUGH: u64 = 60;
/// The newest part a summary leaves alone.
const NEWEST: u64 = 25;
/// The most an input may fill. The rest is for the reply and for mistakes in the estimate.
const MOST: u64 = 95;

/// What all conversations share, until the app closes.
pub struct Contexts {
    store: Arc<dyn ConversationStore>,
    texts: Texts,
    pub(super) windows: LearnedWindows,
}

/// What a run needs to open its conversation.
pub struct OpenChat {
    /// The conversation. It is created when it does not exist.
    pub conversation: ConversationId,
    /// Whose it is.
    pub kind: ChatKind,
    /// The run.
    pub run: RunId,
    /// What the gatekeeper lets into the context.
    pub selection: ContextSelection,
    /// What the run may do. The model is told when it is not everything.
    pub mode: Mode,
    /// Writes summaries: the small model, or the model of the run when there is none.
    pub summariser: Arc<dyn Model>,
}

impl Contexts {
    /// Takes the place where conversations are kept, and the texts.
    pub fn new(store: Arc<dyn ConversationStore>, texts: Texts) -> Self {
        Self {
            store,
            texts,
            windows: LearnedWindows::default(),
        }
    }

    /// Opens a conversation for a run, which must hold its lease.
    pub async fn open(self: &Arc<Self>, open: OpenChat) -> Result<Chat, ContextError> {
        self.store.begin(open.conversation, open.kind).await?;
        Ok(Chat {
            stored: self.store.load(open.conversation).await?,
            shared: self.clone(),
            open,
            last: None,
        })
    }
}

/// The conversation of one run.
pub struct Chat {
    shared: Arc<Contexts>,
    open: OpenChat,
    stored: StoredConversation,
    /// The input before this one, to say what changed.
    last: Option<Last>,
}

struct Last {
    input: ModelInput,
    size: Tokens,
}

#[async_trait]
impl ConversationContext for Chat {
    async fn record(&mut self, entry: Entry) -> Result<(), ContextError> {
        let OpenChat {
            conversation, run, ..
        } = self.open;
        let after = self.stored.entries.last().map(|last| last.number);
        let store = &self.shared.store;
        let saved = store.add(conversation, after, run, vec![entry]).await?;
        self.stored.entries.extend(saved);
        Ok(())
    }

    /// 1. Read the pins again. 2. Put the fixed parts together. 3. Measure. 4. Shorten when a milestone ended or when it is too
    /// much. 5. Report.
    async fn next_input(
        &mut self,
        request: InputRequest<'_>,
        scope: &RunScope,
    ) -> Result<BuiltInput, ContextError> {
        self.stored.pinned = self.shared.store.pinned(self.open.conversation).await?;
        let OpenChat {
            selection, mode, ..
        } = &self.open;
        let fixed = FixedParts::new(&self.shared.texts, selection, *mode, request.tools)
            .map_err(|error| ContextError::BadPart(error.to_string()))?;
        let window = self.window(&request);
        let mut compaction = self.begin_milestone(&fixed).await?;
        let (mut history, mut size) = self.measured(&fixed);
        if size > percent(window, FULL) {
            if let Some(report) = self.shortened(&fixed, size, window, scope).await? {
                compaction = Some(report);
                (history, size) = self.measured(&fixed);
            }
        }
        if size > percent(window, MOST) {
            return Err(ContextError::DoesNotFit);
        }
        let room = Tokens(window.0.saturating_sub(size.0));
        let history: Vec<_> = history.into_iter().map(|seen| seen.item).collect();
        let input = ModelInput {
            asked_by: self.asked_by(),
            instructions: fixed.instructions.clone(),
            tools: request.tools.to_vec(),
            history,
            changing: fixed.changing.clone(),
            settings: fitted(request.settings, request.info, room),
            cache_key: self.open.conversation,
        };
        let last = self.last.as_ref().map(|last| &last.input);
        let report = build_report(fixed, (size, window), self.compaction(), last, &input);
        self.last = Some(Last {
            input: input.clone(),
            size,
        });
        Ok(BuiltInput {
            input,
            report,
            compaction,
        })
    }
}

impl Chat {
    /// Adds the first entries of a run: what there is to say about its skills, and the user's message.
    pub async fn begin(&mut self, request: UserMessage) -> Result<(), ContextError> {
        let skills = self.open.selection.skills.as_ref();
        if let Some(about) = skills.and_then(|skills| self.stored.about_skills(skills)) {
            self.record(about).await?;
        }
        self.record(Entry::User(request)).await
    }

    fn view(&self) -> View<'_> {
        View {
            entries: &self.stored.entries,
            pinned: &self.stored.pinned,
            compaction: self.compaction(),
        }
    }

    /// The latest compaction that does not belong to undone work.
    fn compaction(&self) -> Option<&Compaction> {
        let mut made = self.stored.compactions.iter().rev();
        made.find(|made| !is_undone(&self.stored.entries, made.at))
    }

    fn measured(&self, fixed: &FixedParts) -> (Vec<Seen>, Tokens) {
        let history = self.view().history();
        let since = self.compaction().map(|made| made.at);
        let size = size_of_history(&history, fixed.size(), since);
        (history, size)
    }

    /// How much the model accepts. A refused input teaches us that it is less than we thought: at most the size we
    /// had worked out for that input, also when the provider names a larger limit, because then our size was too low.
    fn window(&self, request: &InputRequest<'_>) -> Tokens {
        let windows = &self.shared.windows;
        if let Some(refused) = request.too_long {
            let size = self.last.as_ref().map(|last| last.size);
            if let Some(most) = refused.limit.into_iter().chain(size).min() {
                windows.learn(request.model, most);
            }
        }
        windows.window(request.model, request.info)
    }

    /// Shortens the conversation and saves how. `None` when that would not make it smaller.
    async fn shortened(
        &mut self,
        fixed: &FixedParts,
        before: Tokens,
        window: Tokens,
        scope: &RunScope,
    ) -> Result<Option<CompactionReport>, ContextError> {
        let limits = Limits {
            fixed: fixed.size(),
            enough: percent(window, ENOUGH),
            newest: percent(window, NEWEST),
        };
        scope.live.send(LiveEvent::Waiting(WaitingFor::Compaction));
        let summariser = self.open.summariser.as_ref();
        let shortened = shorten(self.view(), limits, summariser, scope).await;
        scope.live.send(LiveEvent::WaitOver);
        if scope.cancel.is_cancelled() {
            return Err(ContextError::Cancelled);
        }
        let Some(shortened) = shortened.filter(|shortened| shortened.size < before) else {
            return Ok(None);
        };
        self.save(&shortened.compaction).await?;
        Ok(Some(compaction_report(self.view(), before, shortened)))
    }

    /// Leaves out what belongs to an earlier milestone of a plan. `None` when no new one begins.
    async fn begin_milestone(
        &mut self,
        fixed: &FixedParts,
    ) -> Result<Option<CompactionReport>, ContextError> {
        let Some(compaction) = new_milestone(self.view()) else {
            return Ok(None);
        };
        let (_, before) = self.measured(fixed);
        self.save(&compaction).await?;
        let (_, size) = self.measured(fixed);
        let shortened = Shortened {
            compaction,
            size,
            method: CompactionMethod::NewMilestone,
            usage: Usage::default(),
        };
        Ok(Some(compaction_report(self.view(), before, shortened)))
    }

    async fn save(&mut self, compaction: &Compaction) -> Result<(), ContextError> {
        let store = &self.shared.store;
        store
            .compact(self.open.conversation, compaction.clone())
            .await?;
        self.stored.compactions.push(compaction.clone());
        Ok(())
    }

    /// The user, when their message has no reply yet. The message of a sub-agent's conversation is from an agent.
    fn asked_by(&self) -> AskedBy {
        let ChatKind::User = self.open.kind else {
            return AskedBy::Agent;
        };
        // Not from what the model sees: when a summary stands for the replies, an old message would look new.
        let mut entries = self.stored.entries.iter().rev();
        let said = entries.find(|saved| matches!(saved.entry, Entry::User(_) | Entry::Reply(_)));
        match said {
            Some(saved) if matches!(saved.entry, Entry::User(_)) => AskedBy::User,
            Some(_) | None => AskedBy::Agent,
        }
    }
}

fn percent(window: Tokens, part: u64) -> Tokens {
    Tokens(window.0 * part / 100)
}

/// The same settings, with a reply that fits into the rest of the window.
fn fitted(mut settings: ReplySettings, info: &ModelInfo, room: Tokens) -> ReplySettings {
    if settings.max_output.unwrap_or(info.max_output) > room {
        settings.max_output = Some(room);
    }
    settings
}
