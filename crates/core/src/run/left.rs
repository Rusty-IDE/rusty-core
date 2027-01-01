//! What is left of a run's limits.

use super::progress::Used;
use crate::protocol::{Cost, Limits, RunEvent, SavedEvent, Timestamp};

/// What a sub-agent of this run may still use. Counted from the saved events, so that nothing has to be kept in step with
/// the run while it works.
pub fn what_is_left(limits: &Limits, events: &[SavedEvent], now: Timestamp) -> Limits {
    let used = used_until_now(events, now);
    let time = (now - used.started).to_std().unwrap_or_default();
    let time = time.saturating_sub(used.paused);
    let Cost(cost) = used.models.cost.unwrap_or_default();
    Limits {
        turns: limits.turns.map(|most| most.saturating_sub(used.turns)),
        tool_calls: (limits.tool_calls).map(|most| most.saturating_sub(used.tool_calls)),
        time: limits.time.map(|most| most.saturating_sub(time)),
        cost: (limits.cost).map(|Cost(most)| Cost(most.saturating_sub(cost))),
    }
}

/// Counts what the loop counts while it works.
fn used_until_now(events: &[SavedEvent], now: Timestamp) -> Used {
    let mut used = Used::new(events.first().map_or(now, |first| first.at));
    let mut paused_at = now;
    for SavedEvent { at, event, .. } in events {
        match event {
            RunEvent::ModelReplied { usage, .. } => {
                used.turns += 1;
                used.models.add(usage);
            }
            RunEvent::ToolsAskedModel { usage } | RunEvent::AgentFinished { usage, .. } => {
                used.models.add(usage);
            }
            RunEvent::Compacted(report) => used.models.add(&report.usage),
            RunEvent::ModelPicked(pick) => used.models.add(&pick.usage),
            RunEvent::ToolFinished { .. } => used.tool_calls += 1,
            RunEvent::Paused => paused_at = *at,
            RunEvent::Resumed => used.paused += (*at - paused_at).to_std().unwrap_or_default(),
            RunEvent::LetIn(_)
            | RunEvent::Rejected(_)
            | RunEvent::ServerMissing { .. }
            | RunEvent::InputBuilt(_)
            | RunEvent::SmartToolAsked { .. }
            | RunEvent::ToolDecided { .. }
            | RunEvent::ApprovalAnswered { .. }
            | RunEvent::FinishChecked(_)
            | RunEvent::GoalReviewed(_)
            | RunEvent::MessageRead(_)
            | RunEvent::MessagesReturned(_)
            | RunEvent::AgentStarted { .. }
            | RunEvent::JobStarted(_)
            | RunEvent::JobFinished(_)
            | RunEvent::Finished(_) => {}
        }
    }
    used
}
