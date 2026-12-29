//! How test programs print a test that failed.

use std::sync::LazyLock;

use regex::Regex;

use super::Problem;
use crate::tools::built_in::patterns::pattern;

/// Rust: thread 'tests::adds' (12) panicked at src/lib.rs:3:33:
static PANIC: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^thread '(?<name>.+?)'(?: \(\d+\))? panicked at (?<file>[^':]+):(?<line>\d+):\d+:$")
});

/// Vitest: ` FAIL  a.test.ts > sum > adds`. Jest: `  ● sum › adds`.
static FAILED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s*(?:FAIL\s+(?:\|.+?\|\s+)?(?<file>\S+) > |● )(?<name>.+)$"));

/// The line of the test in what follows, such as ` ❯ a.test.ts:2:64` or `at Object.<anonymous> (src/a.test.js:3:5)`.
static FRAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^\s*(?:❯ |at (?:.*\()?)(?:file://)?(?<file>[^\s()]+?):(?<line>\d+):\d+\)?$")
});

/// Pytest: `FAILED tests/test_a.py::test_adds - assert 1 == 2`, after all details.
static SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:FAILED|ERROR) (?<file>[^\s:]+\.py)(?:::(?<name>\S+))?(?: - (?<message>.+))?$")
});

/// The line of each of them, printed with the details before: `tests/test_a.py:4: AssertionError`.
pub(super) static PYTEST_PLACE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^(?<file>[^\s:]+\.py):(?<line>\d+): (?:\w*(?:Error|Exception|Exit|Interrupt)|Failed)$",
    )
});

/// How many lines after a failure still belong to it.
const LINES: usize = 40;

/// Every test that failed.
pub(super) fn from_test_programs(output: &str) -> Vec<Problem> {
    let lines: Vec<_> = output.lines().collect();
    let mut problems = Vec::new();
    // Each place belongs to the first failure of its file that has none yet.
    let mut places: Vec<(&str, Option<u32>)> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let after = &lines[at + 1..];
        if let Some(found) = PYTEST_PLACE.captures(line) {
            let file = found.name("file").map_or("", |file| file.as_str());
            places.push((file, found["line"].parse().ok()));
        } else if let Some(found) = PANIC.captures(line) {
            let said: Vec<_> = after
                .iter()
                .take_while(|line| !line.trim().is_empty() && !line.starts_with("note: "))
                .take(3)
                .map(|line| line.trim())
                .collect();
            problems.push(Problem {
                file: found["file"].into(),
                line: found["line"].parse().ok(),
                message: format!("{}: {}", &found["name"], said.join(", ")),
                is_warning: false,
            });
        } else if let Some(found) = FAILED.captures(line) {
            let file = found.name("file").map(|file| file.as_str());
            problems.extend(javascript(file, &found["name"], after));
        } else if let Some(found) = SUMMARY.captures(line) {
            let place = places.iter().position(|(file, _)| **file == found["file"]);
            let line = place.map(|place| places.remove(place).1);
            let part = |name| found.name(name).map_or("failed", |part| part.as_str());
            problems.push(Problem {
                file: found["file"].into(),
                line: line.flatten(),
                message: format!("{}: {}", part("name"), part("message")),
                is_warning: false,
            });
        }
    }
    problems
}

/// A failed test of Vitest or Jest. `None` when no file is known.
fn javascript(file: Option<&str>, name: &str, after: &[&str]) -> Option<Problem> {
    let own: Vec<_> = after
        .iter()
        .take(LINES)
        .take_while(|line| !FAILED.is_match(line))
        .collect();
    let mut frames = own.iter().filter_map(|line| FRAME.captures(line));
    let frame = frames.find(|frame| !frame["file"].contains("node_modules"));
    let said = own
        .iter()
        .map(|line| line.trim())
        .find(|line| !line.is_empty());
    let file = frame.as_ref().map(|frame| &frame["file"]).or(file)?;
    Some(Problem {
        file: file.into(),
        line: frame.as_ref().and_then(|frame| frame["line"].parse().ok()),
        message: format!("{name}: {}", said.unwrap_or("failed")),
        is_warning: false,
    })
}
