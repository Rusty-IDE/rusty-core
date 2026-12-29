//! Writes a case for the model and for people.

use super::case::{Case, Claim, ClaimStatus, Evidence, Shows};
use crate::protocol::CaseStatus;

/// What the model needs to go on: the question, the claims, and the number of each piece of evidence.
pub fn for_the_model(case: &Case) -> String {
    let mut lines = vec![
        format!("Case {} ({}): {}", case.id, status(case.status), case.title),
        format!("Question: {}", case.question),
    ];
    lines.extend(case.claims.iter().map(|claim| claim_line(case, claim)));
    lines.push(format!(
        "{} pieces of evidence. * means that something ran.",
        case.evidence.len()
    ));
    lines.join("\n")
}

/// One line for a list of cases.
pub fn in_a_list(case: &Case) -> String {
    format!("- {} ({}): {}", case.id, status(case.status), case.title)
}

/// The whole case, for `case.md`.
///
/// Known weakness: chapters that the old core wrote about how a program behaves are only in `case.json` after a change.
pub fn for_people(case: &Case) -> String {
    let mut text = format!(
        "# {}\n\n- **Status:** {}\n- **Question:** {}\n",
        case.title,
        status(case.status),
        case.question
    );
    if let Some(needs) = &case.pause_reason {
        text += &format!("- **Needs:** {needs}\n");
    }
    if let Some(answer) = &case.answer {
        text += &format!("\n## Answer\n\n{answer}\n");
    }
    text += "\n## Claims\n\n";
    for claim in &case.claims {
        text += &format!("- {}\n", claim_line(case, claim));
        if !claim.note.is_empty() {
            text += &format!("  - {}\n", claim.note);
        }
    }
    text += "\n## Evidence\n\n";
    for seen in &case.evidence {
        text += &evidence_lines(seen);
    }
    text
}

/// Such as `H1 [confirmed] The cache is cold. | for: E1, E2* | against: E3`.
fn claim_line(case: &Case, claim: &Claim) -> String {
    let known = match claim.status {
        ClaimStatus::Open => "open",
        ClaimStatus::Confirmed if claim.static_only => "confirmed, but nothing was run",
        ClaimStatus::Confirmed => "confirmed",
        ClaimStatus::Refuted => "refuted",
        ClaimStatus::Dropped => "undecided",
    };
    let mut line = format!("{} [{known}] {}", claim.id, claim.statement);
    for (side, shows) in [("for", Shows::Supports), ("against", Shows::Refutes)] {
        let evidence: Vec<_> = case.evidence_for(&claim.id, shows).map(name).collect();
        if !evidence.is_empty() {
            line += &format!(" | {side}: {}", evidence.join(", "));
        }
    }
    line
}

fn evidence_lines(seen: &Evidence) -> String {
    let mut text = format!("- **{}** {}\n", name(seen), seen.summary);
    for (what, value) in [("At", &seen.location), ("From", &seen.source)] {
        if !value.is_empty() {
            text += &format!("  - {what}: `{value}`\n");
        }
    }
    if let Some(file) = &seen.detail_file {
        text += &format!("  - Output: [{file}]({file})\n");
    }
    text
}

/// The id, with a star when something ran.
fn name(seen: &Evidence) -> String {
    let star = if seen.kind.ran() { "*" } else { "" };
    format!("{}{star}", seen.id)
}

fn status(status: CaseStatus) -> &'static str {
    match status {
        CaseStatus::Open => "open",
        CaseStatus::Paused => "paused",
        CaseStatus::Concluded => "finished",
    }
}
