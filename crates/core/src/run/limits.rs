//! Whether a run has to stop.

use super::progress::Used;
use crate::protocol::{Cost, Limits, Reason, Timestamp};

/// The first limit that is reached. Looked at between two turns, so a long reply or tool can go past it.
pub(super) fn reached(limits: &Limits, used: &Used, now: Timestamp) -> Option<Reason> {
    let time = (now - used.started).to_std().unwrap_or_default();
    let time = time.saturating_sub(used.paused);
    let cost = used.models.cost.unwrap_or_default();
    let reached = if let Some(most) = limits.turns.filter(|most| used.turns >= *most) {
        format!("{most} turns")
    } else if let Some(most) = limits.tool_calls.filter(|most| used.tool_calls >= *most) {
        format!("{most} tool calls")
    } else if let Some(most) = limits.time.filter(|most| time >= *most) {
        format!("{} minutes", most.as_secs().div_ceil(60))
    } else if let Some(most) = limits.cost.filter(|most| cost >= *most) {
        dollars(most)
    } else {
        return None;
    };
    Some(Reason::new(format!("the limit of {reached} is reached")))
}

/// Whether the next turn is the last one, after others.
pub(super) fn is_last_turn(limits: &Limits, used: &Used) -> bool {
    used.turns > 0 && limits.turns == Some(used.turns + 1)
}

fn dollars(Cost(millionths): Cost) -> String {
    let cents = millionths.div_ceil(10_000);
    format!("${}.{:02}", cents / 100, cents % 100)
}
