//! How much of the subscription is used.

use chrono::DateTime;
use serde_json::Value;

use crate::models::{Quota, QuotaLimit};

/// Reads the answer. Every limit is shown, also one we do not know, because GitHub is changing what it counts.
pub fn read(answer: &Value) -> Quota {
    let resets_at = answer["quota_reset_date_utc"].as_str();
    let resets_at = resets_at.and_then(|at| DateTime::parse_from_rfc3339(at).ok());
    let limits = answer["quota_snapshots"].as_object().into_iter().flatten();
    let limits = limits.filter(|(_, limit)| limit.is_object());
    let resets_at = resets_at.map(|at| at.to_utc());
    let limits = limits.map(|(name, limit)| QuotaLimit {
        label: label(name),
        resets_at,
        ..amounts(limit)
    });
    Quota {
        subscription: answer["copilot_plan"].as_str().map(str::to_owned),
        limits: limits.collect(),
    }
}

fn amounts(limit: &Value) -> QuotaLimit {
    if limit["unlimited"] == true {
        return QuotaLimit {
            is_unlimited: true,
            ..QuotaLimit::default()
        };
    }
    let may_go_on = limit["overage_permitted"] == true;
    QuotaLimit {
        used_percent: limit["percent_remaining"].as_f64().map(|left| 100.0 - left),
        left: limit["remaining"].as_f64(),
        total: limit["entitlement"].as_f64(),
        extra_used: limit["overage_count"].as_f64().filter(|_| may_go_on),
        ..QuotaLimit::default()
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
