//! Looks for criteria that `verification.md` does not show.

use super::numbers::numbers_in;

/// What is still open, for the model. Lines such as `- C3: not met` count, and criteria that are not there at all.
pub(crate) fn not_shown(verification: &str, criteria: &[u32]) -> Vec<String> {
    let shown = numbers_in(verification, 'C');
    let missing = criteria.iter().filter(|number| !shown.contains(number));
    let missing: Vec<_> = missing.map(|number| format!("C{number}")).collect();
    let missing = (!missing.is_empty()).then(|| {
        format!(
            "verification.md does not say anything about {}.",
            missing.join(", ")
        )
    });
    let not_met = verification.lines().filter(|line| {
        let is_not = line.to_lowercase().contains("not met");
        is_not && !numbers_in(line, 'C').is_empty()
    });
    let not_met = not_met.map(|line| line.trim().trim_start_matches("- ").to_owned());
    missing.into_iter().chain(not_met).collect()
}
