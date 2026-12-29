//! Which model works on a run.

use super::{parts::CoreParts, StartError};
use crate::{
    context::{
        conversation::{is_undone, StoredConversation},
        cut_middle,
    },
    models::hide_secrets,
    protocol::{
        Entry, Level, ModelChoice, ModelPick, ModelRef, NotRated, Rating, Reason, RunEvent,
        RunPass, SavedEntry, SavedEvent, Sequence, StoreError, Usage, UserMessage, WorkToRate,
    },
};

/// From this many percent a rating counts as sure. Of the ratings the old core saved, 31 of 68 were below it.
const SURE: u8 = 60;

/// How many earlier messages the rater reads, and how many characters of each.
const EARLIER: usize = 4;
const LONGEST_EARLIER: usize = 1_000;

/// The model of the request, or with Auto the one for the level of the work. It stays for the whole run, its sub-agents and
/// the reviews of its goal.
///
/// | How sure the rating is | A new chat | A chat that has a level |
/// |---|---|---|
/// | Sure | The rated level | The rated level |
/// | Not sure | The rated level, or one more when a higher one is the next likely | Its level stays |
/// | There is none | The user has to pick a model | Its level stays |
///
/// A chat keeps its level so easily because another model starts without the cache and the hidden thinking of the last
/// one.
pub(super) async fn pick_model(
    pass: &RunPass,
    request: &UserMessage,
    chat: &StoredConversation,
    core: &CoreParts,
) -> Result<ModelRef, StartError> {
    let levels = match &pass.models {
        ModelChoice::One(model) => return Ok(model.clone()),
        ModelChoice::Auto(levels) => levels,
    };
    let rater = core.rater.as_ref();
    let rater = rater.ok_or_else(|| StartError::because("nothing can rate the work"))?;
    let last = last_level(chat, core).await?;
    let work = work_to_rate(request, chat);
    let rating = rater.rate(&work, &levels.rated_by).await;
    let usage = usage_of(&rating);
    let decided = decide(rating, last);
    let (level, why) = decided.map_err(|NotRated(why)| {
        StartError::because(format!("{why}. Pick a model for this message."))
    })?;
    let model = levels.of(level).clone();
    let pick = ModelPick {
        model: model.clone(),
        level,
        reason: Reason(why),
        usage,
    };
    let picked = RunEvent::ModelPicked(pick);
    core.events.append(pass.run, &picked).await?;
    Ok(model)
}

fn usage_of(rating: &Result<Rating, NotRated>) -> Usage {
    let usage = rating.as_ref().map(|rating| rating.usage.clone());
    usage.unwrap_or_default()
}

/// The level, and why.
fn decide(
    rating: Result<Rating, NotRated>,
    last: Option<Level>,
) -> Result<(Level, String), NotRated> {
    let Rating {
        level,
        second,
        certainty,
        ..
    } = match (rating, last) {
        (Ok(rating), _) => rating,
        (Err(NotRated(why)), Some(last)) => {
            return Ok((
                last,
                format!("{why}. The chat stays at {} work", last.name()),
            ))
        }
        (Err(problem), None) => return Err(problem),
    };
    let rated = format!("{} work, {certainty}% sure", level.name());
    Ok(match last {
        Some(last) if certainty < SURE && last != level => {
            let last_name = last.name();
            (
                last,
                format!("{rated}, so the chat stays at {last_name} work"),
            )
        }
        None if certainty < SURE && second > level => {
            let higher = level.higher();
            let name = higher.name();
            (higher, format!("{rated}, so one level higher: {name} work"))
        }
        Some(_) | None => (level, rated),
    })
}

/// The level of the chat's last run. `None` when the user picked its model.
async fn last_level(
    chat: &StoredConversation,
    core: &CoreParts,
) -> Result<Option<Level>, StoreError> {
    let Some(run) = chat.entries.iter().rev().find_map(|saved| saved.run) else {
        return Ok(None);
    };
    let events = core.stores.events.read(run, Sequence(0)).await?;
    Ok(picked_in(&events).map(|pick| pick.level))
}

/// What Auto picked in a run. `None` when the user picked the model.
pub(super) fn picked_in(events: &[SavedEvent]) -> Option<&ModelPick> {
    events.iter().find_map(|saved| {
        let RunEvent::ModelPicked(pick) = &saved.event else {
            return None;
        };
        Some(pick)
    })
}

pub(super) fn work_to_rate(request: &UserMessage, chat: &StoredConversation) -> WorkToRate {
    let counts = |saved: &&SavedEntry| !is_undone(&chat.entries, saved.number);
    let said = chat.entries.iter().rev().filter(counts);
    let said = said.filter_map(|saved| said_in(&saved.entry));
    let mut earlier: Vec<_> = said.take(EARLIER).collect();
    earlier.reverse();
    WorkToRate {
        earlier,
        request: without_secrets(&request.text()),
    }
}

/// What the user or the model said, in short. A reply that calls tools is only a step on the way.
fn said_in(entry: &Entry) -> Option<String> {
    let (who, text) = if let Entry::User(message) = entry {
        ("User", message.text())
    } else if let Entry::Reply(reply) = entry {
        let is_step = !reply.tool_calls().is_empty();
        ("Assistant", (!is_step).then(|| reply.text())?)
    } else {
        return None;
    };
    let short = cut_middle(&without_secrets(&text), LONGEST_EARLIER);
    (!text.trim().is_empty()).then(|| format!("{who}: {short}"))
}

/// Whatever the user wants for the model itself: how hard the work is never depends on a secret.
fn without_secrets(text: &str) -> String {
    hide_secrets(text).unwrap_or_else(|| text.into())
}
