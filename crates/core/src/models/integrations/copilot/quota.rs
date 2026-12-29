//! How much of the subscription is used.

use chrono::DateTime;
use serde_json::Value;

use crate::models::{Quota, QuotaLimit};

/// Reads the answer. Every limit is shown, also one we do not know, because GitHub is changing what it counts.
pub fn read(answer: &Value) -> Quota {
    let resets_at = answer["quota_reset_date_utc"].as_str();
    let resets_at = resets_at.and_then(|at| DateTime::parse_from_rfc3339(at).ok());
    let limits = answer["quota_snapshots"].as_object().into_iter().flatten();
    // What has no limit is not a limit.
    let limits = limits.filter(|(_, limit)| limit.is_object() && limit["unlimited"] != true);
    let limits = limits.map(|(name, limit)| QuotaLimit {
        label: label(name),
        used_percent: limit["percent_remaining"].as_f64().map(|left| 100.0 - left),
        resets_at: resets_at.map(|at| at.to_utc()),
    });
    Quota {
        subscription: answer["copilot_plan"].as_str().map(str::to_owned),
        limits: limits.collect(),
    }
}

fn label(name: &str) -> String {
    match name {
        "premium_interactions" => "Premium requests".into(),
        "chat" => "Chat requests".into(),
        "completions" => "Code completions".into(),
        other => other.replace('_', " "),
    }
}
