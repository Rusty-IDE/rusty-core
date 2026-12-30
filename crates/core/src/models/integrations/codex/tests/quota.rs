//! How much of the subscription is used.

use serde_json::json;

use crate::models::integrations::codex::quota::read;

#[test]
fn it_tells_the_limits_and_what_was_bought_in_addition() {
    let week = json!({ "limit_window_seconds": 604_800, "used_percent": 12.0, "reset_at": 60 });
    let answer = json!({
        "plan_type": "plus",
        "rate_limit": { "primary_window": week, "secondary_window": null },
        "credits": { "has_credits": true, "unlimited": false, "balance": "7.5" },
    });
    let quota = read(&answer);
    let limits: Vec<_> = quota
        .limits
        .iter()
        .map(|limit| (&*limit.label, limit.used_percent, limit.left))
        .collect();
    assert_eq!(
        limits,
        [
            ("7 days", Some(12.0), None),
            ("Extra credits", None, Some(7.5))
        ]
    );
    let nothing_bought = json!({ "credits": { "has_credits": false, "balance": "0" } });
    assert!(read(&nothing_bought).limits.is_empty());
}
