//! What a model reads of the history, before it is written in a provider's format.

use std::borrow::Cow;

use crate::models::{Adjustments, HiddenThinking, JsonForm, SentPictures};
use crate::protocol::{
    CallId, Detail, Entry, HistoryItem, MessagePart, ModelError, ModelInfo, ModelInput, Note,
    Picture, Reply, ReplyFormat, ToolOutcome, UserMessage,
};

/// Every provider knows only these three.
#[derive(Debug, PartialEq)]
pub enum Said<'a> {
    /// Read as coming from the user. Notes of the core are inside a tag, so the model can tell them apart.
    User(String),
    /// What the model said before.
    Reply(&'a Reply),
    /// The answer to a tool call.
    ToolResult {
        /// The call.
        call: &'a CallId,
        /// What the model reads.
        text: Cow<'a, str>,
        /// What it sees.
        pictures: Vec<&'a Picture>,
    },
}

/// Stands for a picture that is not sent.
const NOT_SEEN: &str = "[There is a picture here that you cannot see. Do not say how it looks.]";

/// The texts of the instructions. The last one asks for JSON when the setting of the provider cannot be used.
pub fn instructions(input: &ModelInput, adjustments: &Adjustments) -> Vec<String> {
    let mut texts: Vec<_> = input
        .instructions
        .iter()
        .map(|part| part.text.clone())
        .collect();
    if let (ReplyFormat::Json { schema, .. }, JsonForm::InWords) =
        (&input.settings.format, adjustments.json)
    {
        texts.push(json_in_words(schema));
    }
    texts
}

/// Asks for an answer with this schema, where the setting of the provider cannot be used.
pub fn json_in_words(schema: &serde_json::Value) -> String {
    format!(
        "Give your final answer only as JSON that fits this schema, without any other words:\n{schema}"
    )
}

/// The schema that goes into the setting of the provider, with its name.
pub fn schema_setting<'a>(
    input: &'a ModelInput,
    adjustments: &Adjustments,
) -> Option<(&'a str, &'a serde_json::Value)> {
    match &input.settings.format {
        ReplyFormat::Json { name, schema } if adjustments.json == JsonForm::Setting => {
            Some((name, schema))
        }
        ReplyFormat::Json { .. } | ReplyFormat::Text => None,
    }
}

/// Everything after the instructions, in the order the model reads it.
pub struct Conversation<'a> {
    /// The history, with the facts for this run after the latest message of the user.
    pub items: Vec<Said<'a>>,
    /// Where that message is.
    request: usize,
}

impl<'a> Conversation<'a> {
    /// The conversation of an input.
    ///
    /// The facts are not at the end, where they would move with every call. Everything before a reply then stays as it
    /// was while the run goes on. The provider's cache needs that, and some models refuse their hidden thinking
    /// otherwise.
    ///
    /// Known weakness: the next run has its own facts, and those of the last run are gone from the middle. The provider
    /// then reads everything after them again. Keeping the facts in the history would avoid it.
    pub fn new(
        input: &'a ModelInput,
        info: &ModelInfo,
        adjustments: &Adjustments,
    ) -> Result<Self, ModelError> {
        let is_user = |item: &HistoryItem| matches!(item, HistoryItem::Entry(Entry::User(_)));
        let request = input.history.iter().rposition(is_user);
        let request = request.unwrap_or(input.history.len().saturating_sub(1));
        let items: Result<Vec<_>, _> = input.history.iter().map(said).collect();
        let mut items = items?;
        let most = match (info.can.see_pictures, adjustments.pictures) {
            (true, SentPictures::Send) => usize::MAX,
            (true, SentPictures::OnlyNewest) => 1,
            (false, _) | (true, SentPictures::LeaveOut) => 0,
        };
        show_newest(&mut items, most);
        let facts = input.changing.iter();
        let facts = facts.map(|part| Said::User(tagged("current", &part.name.0, &part.text)));
        let after = items.len().min(request + 1);
        items.splice(after..after, facts);
        Ok(Self { items, request })
    }

    /// Whether the hidden thinking of the reply at this place goes back.
    pub fn sends_thinking(&self, place: usize, adjustments: &Adjustments) -> bool {
        match adjustments.hidden_thinking {
            HiddenThinking::Send => true,
            HiddenThinking::SinceRequest => place > self.request,
            HiddenThinking::LeaveOut => false,
        }
    }
}

/// Whether the request has a picture.
pub fn sends_pictures(input: &ModelInput, info: &ModelInfo, adjustments: &Adjustments) -> bool {
    let has_one = |item: &HistoryItem| {
        matches!(item, HistoryItem::Entry(Entry::ToolResult { outcome, .. })
            if outcome.pictures().next().is_some())
    };
    info.can.see_pictures
        && adjustments.pictures != SentPictures::LeaveOut
        && input.history.iter().any(has_one)
}

/// Leaves out all pictures but the newest ones, and says so.
fn show_newest(items: &mut [Said<'_>], most: usize) {
    let mut shown = 0;
    for said in items.iter_mut().rev() {
        let Said::ToolResult { text, pictures, .. } = said else {
            continue;
        };
        shown += pictures.len();
        if !pictures.is_empty() && shown > most {
            pictures.clear();
            *text = format!("{text}\n{NOT_SEEN}").into();
        }
    }
}

/// Who said an item. Refuses what the context should have turned into a note, so that nothing is left out in silence.
pub fn said(item: &HistoryItem) -> Result<Said<'_>, ModelError> {
    let entry = match item {
        HistoryItem::Summary(text) => {
            let tagged = format!("<earlier_conversation>\n{text}\n</earlier_conversation>");
            return Ok(Said::User(tagged));
        }
        HistoryItem::Entry(entry) => entry,
    };
    match entry {
        Entry::User(message) => Ok(Said::User(text_of(message))),
        Entry::Reply(reply) => Ok(Said::Reply(reply)),
        Entry::ToolResult { call, outcome } => Ok(Said::ToolResult {
            call,
            text: result(outcome).into(),
            pictures: outcome.pictures().collect(),
        }),
        Entry::JobFinished(job) => Ok(Said::User(tagged(
            "background_job",
            &job.info.label,
            result(&job.outcome),
        ))),
        Entry::Advice(note) => {
            let Note { name, text, .. } = note;
            Ok(Said::User(tagged("note", name, text)))
        }
        Entry::SkillChosen(_)
        | Entry::WorkflowStarted(_)
        | Entry::WorkflowLeft
        | Entry::Goal(_)
        | Entry::Undone(_)
        | Entry::CarriedOver(_) => Err(ModelError::BadRequest(Detail {
            text: "the history holds an entry that no model can read".into(),
        })),
    }
}

/// A picture as an address that holds all of it, as both formats of OpenAI want it.
pub fn as_address(picture: &Picture) -> String {
    let kind = picture.format.media_type();
    format!("data:{kind};base64,{}", picture.data.base64())
}

/// Text of the core in a tag, with the name of what it is about.
fn tagged(tag: &str, name: &str, text: &str) -> String {
    format!("<{tag} name=\"{name}\">\n{text}\n</{tag}>")
}

fn text_of(message: &UserMessage) -> String {
    let texts = message.parts.iter();
    let texts: Vec<_> = texts.map(|MessagePart::Text(text)| text.as_str()).collect();
    texts.join("\n\n")
}

fn result(outcome: &ToolOutcome) -> &str {
    match outcome {
        ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. } => text,
        ToolOutcome::Stopped { .. } => "Stopped before it ended.",
    }
}
