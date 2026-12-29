//! What test programs print.

use std::sync::LazyLock;

use regex::RegexSet;

use crate::tools::built_in::patterns::any_of;

/// A test, or a file of tests, that passed or was skipped.
static PASSED: LazyLock<RegexSet> = LazyLock::new(|| {
    any_of(&[
        // cargo test and nextest
        r"^test .+ \.\.\. (ok|ignored)(, .*)?$",
        r"^\s+PASS \[",
        // vitest and jest
        r"^\s*[✓↓] ",
        r"^PASS\s+\S",
        // pytest
        r"::\S+ PASSED(\s+\[\s*\d+%\])?$",
        r"^\S+\.py [.s]+\s+\[\s*\d+%\]$",
    ])
});

/// Leaves out what passed, and test programs that had no test to run.
pub(super) fn shorten(output: &str) -> String {
    let lines: Vec<_> = output
        .lines()
        .filter(|line| !PASSED.is_match(line))
        .collect();
    without_empty_programs(&lines).join("\n")
}

/// Cargo runs one program for each file of tests, and many have none:
///
/// ```text
///      Running unittests src/main.rs (target/debug/deps/app-1f)
///
/// running 0 tests
///
/// test result: ok. 0 passed; 0 failed; ...
/// ```
fn without_empty_programs<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut kept: Vec<&str> = Vec::new();
    let mut skipping = false;
    for line in lines {
        if *line == "running 0 tests" {
            skipping = true;
            while kept.last().is_some_and(|line| line.is_empty()) {
                kept.pop();
            }
            if kept.last().is_some_and(|line| names_program(line)) {
                kept.pop();
            }
        } else if skipping {
            skipping = !line.starts_with("test result:");
        } else {
            kept.push(line);
        }
    }
    kept
}

fn names_program(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("Running ") || line.starts_with("Doc-tests ")
}
