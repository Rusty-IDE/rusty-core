//! Looks for secrets before anything is sent.

use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use async_trait::async_trait;

use super::secrets::{hide, hide_in};
use crate::protocol::{
    Detail, Entry, Fact, HistoryItem, LiveEvent, Model, ModelError, ModelInfo, ModelInput, Reason,
    Reply, RunScope, SecretPolicy, Section,
};

/// Wraps a model and applies the secret policy to every input.
///
/// Always the outermost wrapper, so a retry cannot send something that was not scanned. Summaries use the
/// same wrapped model.
///
/// Known weakness: nobody can search a picture for secrets, so what is on a page is seen by the model.
///
/// The user is told once for each run, also when the secret was hidden, because the model then misses something.
pub struct Shielded {
    model: Arc<dyn Model>,
    policy: SecretPolicy,
    told: AtomicBool,
}

impl Shielded {
    /// Applies `policy` to everything sent to `model`.
    pub fn new(model: Arc<dyn Model>, policy: SecretPolicy) -> Self {
        Self {
            model,
            policy,
            told: AtomicBool::new(false),
        }
    }

    fn tell(&self, text: &str, scope: &RunScope) {
        if !self.told.swap(true, Ordering::Relaxed) {
            scope.live.send(LiveEvent::Warning(Reason::new(text)));
        }
    }

    /// The input that may be sent.
    fn checked<'a>(
        &self,
        input: &'a ModelInput,
        scope: &RunScope,
    ) -> Result<Cow<'a, ModelInput>, ModelError> {
        if self.policy == SecretPolicy::Off {
            return Ok(Cow::Borrowed(input));
        }
        let mut hidden = input.clone();
        let found = hide_all(&mut hidden)?;
        if found == 0 {
            return Ok(Cow::Borrowed(input));
        }
        match self.policy {
            SecretPolicy::Off => Ok(Cow::Borrowed(input)),
            SecretPolicy::Warn => {
                self.tell(
                    "something that looks like a key or password was sent to the model",
                    scope,
                );
                Ok(Cow::Borrowed(input))
            }
            SecretPolicy::Mask => {
                self.tell(
                    "something that looks like a key or password was hidden from the model",
                    scope,
                );
                Ok(Cow::Owned(hidden))
            }
            SecretPolicy::Block => Err(ModelError::Blocked(Detail {
                text: format!("{found} texts hold something that looks like a key or password"),
            })),
        }
    }
}

#[async_trait]
impl Model for Shielded {
    fn info(&self) -> &ModelInfo {
        self.model.info()
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let input = self.checked(input, scope)?;
        self.model.reply(&input, scope).await
    }
}

/// Hides every secret and says how many texts had one. The descriptions of our own tools hold none.
fn hide_all(input: &mut ModelInput) -> Result<usize, ModelError> {
    let mut found = 0;
    let sections = input.instructions.iter_mut().chain(&mut input.changing);
    for Section { text, .. } in sections {
        found += hide_text(text);
    }
    for item in &mut input.history {
        found += match item {
            HistoryItem::Summary(text) => hide_text(text),
            HistoryItem::Entry(entry) => hide_in_entry(entry)?,
        };
    }
    Ok(found)
}

fn hide_text(text: &mut String) -> usize {
    match hide(text) {
        Some(hidden) => {
            *text = hidden;
            1
        }
        None => 0,
    }
}

/// Goes through the entry as JSON, so that no text of any kind of entry can be forgotten here.
fn hide_in_entry(entry: &mut Entry) -> Result<usize, ModelError> {
    // The provider's own data came from this provider, and must go back unchanged.
    let kept = if let Entry::Reply(reply) = entry {
        reply.keep.take()
    } else {
        None
    };
    // A picture is no text, and something in it may look like a secret by chance.
    let pictures = if let Entry::ToolResult { outcome, .. } = entry {
        outcome.take_pictures()
    } else {
        Vec::new()
    };
    let unreadable = |error: serde_json::Error| {
        ModelError::BadRequest(Detail {
            text: format!("an entry cannot be searched for secrets: {error}"),
        })
    };
    let mut json = serde_json::to_value(&*entry).map_err(unreadable)?;
    let found = hide_in(&mut json);
    if found > 0 {
        *entry = serde_json::from_value(json).map_err(unreadable)?;
    }
    if let Entry::Reply(reply) = entry {
        reply.keep = kept;
    }
    if let Entry::ToolResult { outcome, .. } = entry {
        let pictures = pictures.into_iter().map(Fact::PictureTaken);
        outcome.facts_mut().extend(pictures);
    }
    Ok(found)
}
