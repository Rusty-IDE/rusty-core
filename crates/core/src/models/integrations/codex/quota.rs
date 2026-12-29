//! How much of the subscription is used.

use chrono::DateTime;
use serde_json::Value;

use crate::models::{Quota, QuotaLimit};

/// Reads the answer. What is missing in it is missing in the result.
pub fn read(answer: &Value) -> Quota {
    let limits = &answer["rate_limit"];
    let windows = [&limits["primary_window"], &limits["secondary_window"]];
    Quota {
        subscription: answer["plan_type"].as_str().map(str::to_owned),
        limits: windows.into_iter().filter_map(limit).collect(),
    }
}

fn limit(window: &Value) -> Option<QuotaLimit> {
    let seconds = window["limit_window_seconds"].as_u64()?;
    let resets_at = window["reset_at"].as_i64();
    Some(QuotaLimit {
        label: match seconds / 3_600 {
            hours if hours >= 48 => format!("{} days", hours / 24),
            hours => format!("{hours} hours"),
        },
        used_percent: window["used_percent"].as_f64(),
        resets_at: resets_at.and_then(|at| DateTime::from_timestamp(at, 0)),
    })
}
