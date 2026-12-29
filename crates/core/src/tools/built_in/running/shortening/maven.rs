//! What Maven prints.

use std::sync::LazyLock;

use regex::RegexSet;

use crate::tools::built_in::patterns::any_of;

/// Lines that say that all is well, or nothing.
static NOISE: LazyLock<RegexSet> = LazyLock::new(|| {
    any_of(&[
        r"^(\[INFO\] )?Download(ing|ed) from \S+: ",
        r"^Progress \(\d+\):",
        r"^\[INFO\]\s*$",
        r"^\[INFO\] -{20,}\s*$",
        r"^\[INFO\] Scanning for projects\.\.\.$",
        r"^\[INFO\] Running \S+$",
        r"^\[INFO\] Tests run: \d+, Failures: 0, Errors: 0, Skipped: \d+, Time elapsed: .* --? in ",
    ])
});

/// Leaves out downloads and the test classes that passed.
pub(super) fn shorten(output: &str) -> String {
    let lines: Vec<_> = output
        .lines()
        .filter(|line| !NOISE.is_match(line))
        .collect();
    lines.join("\n")
}
