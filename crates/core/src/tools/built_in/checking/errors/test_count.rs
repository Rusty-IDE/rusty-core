//! Reads how many tests ran.

use std::sync::LazyLock;

use regex::{Regex, RegexSet};

use crate::tools::built_in::patterns::{any_of, pattern};

/// How many tests ran and how many of them failed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TestCount {
    /// Those that ran.
    pub ran: usize,
    /// Those of them that failed.
    pub failed: usize,
}

/// The lines with the totals. A line has `ran`, `passed` or both, and `failed` when it says so.
static TOTALS: LazyLock<[Regex; 10]> = LazyLock::new(|| {
    [
        // cargo test
        pattern(r"^test result: \w+\. (?<passed>\d+) passed; (?<failed>\d+) failed"),
        // Vitest and Jest
        pattern(
            r"^\s*Tests:?\s+(?:(?<failed>\d+) failed)?[^\d]*(?:\d+ skipped[^\d]*)?(?:(?<passed>\d+) passed)?",
        ),
        // pytest
        pattern(r"^=+ (?:(?<failed>\d+) failed)?[, ]*(?:(?<passed>\d+) passed)?.* in [\d.]+s"),
        // Maven, only the total of a module
        pattern(
            r"^\[\w+\]\s+Tests run: (?<ran>\d+), Failures: (?<failed>\d+), Errors: (?<errors>\d+), Skipped: \d+\s*$",
        ),
        // Swift, first for each group of tests and in the end for all
        pattern(r"^\s*(?<again>Executed) (?<ran>\d+) tests?, with (?<failed>\d+) failures?"),
        // RSpec, ExUnit and Rails
        pattern(
            r"^(?<ran>\d+) (?:examples|example|tests|test|runs)\b.*?, (?<failed>\d+) failures?",
        ),
        // Python without pytest
        pattern(r"^Ran (?<ran>\d+) tests? in "),
        // PHPUnit
        pattern(r"^OK \((?<ran>\d+) tests?"),
        pattern(r"^Tests: (?<ran>\d+), .*?Failures: (?<failed>\d+)"),
        // .NET
        pattern(r"^\w+!\s+- Failed:\s+(?<failed>\d+), Passed:\s+(?<passed>\d+)"),
    ]
});

/// What a program says when nothing fitted the wanted test.
static NOTHING: LazyLock<RegexSet> = LazyLock::new(|| {
    any_of(&[
        r"(?mi)^\W*no tests? (files? )?(found|ran|matched|matches)",
        r"(?m)^NO TESTS RAN",
        r"No tests (found|matching)",
        r"No test matches",
        r"No tests were found",
        r"No matching tests? ",
        r"No tests executed",
        r"(?m)^=+ .*\d+ deselected in ",
        r"(?m)^\s*Tests:?\s+\d+ (skipped|todo)",
    ])
});

/// The total. `None` when the output does not say it.
pub fn test_count(output: &str) -> Option<TestCount> {
    let mut total = None;
    for line in output.lines() {
        let with_number = |form: &Regex| {
            let found = form.captures(line)?;
            let has_number = found.iter().skip(1).flatten().next().is_some();
            has_number.then_some(found)
        };
        let Some(found) = TOTALS.iter().find_map(with_number) else {
            continue;
        };
        let number = |name| -> usize {
            let number = found
                .name(name)
                .and_then(|number| number.as_str().parse().ok());
            number.unwrap_or_default()
        };
        let failed = number("failed") + number("errors");
        let ran = if found.name("ran").is_some() {
            number("ran")
        } else {
            number("passed") + failed
        };
        if found.name("again").is_some() {
            total = None;
        }
        let total: &mut TestCount = total.get_or_insert_with(TestCount::default);
        total.ran += ran;
        total.failed += failed;
    }
    total.or_else(|| says_nothing_ran(output).then(TestCount::default))
}

/// Whether a program says that no test ran. Go says it for each package, and Maven by saying nothing at all.
fn says_nothing_ran(output: &str) -> bool {
    let go = output.contains("[no tests to run]");
    let go_ran = output
        .lines()
        .any(|line| line.starts_with("ok ") && !line.ends_with("[no tests to run]"));
    (go && !go_ran) || output.contains("BUILD SUCCESS") || NOTHING.is_match(output)
}
