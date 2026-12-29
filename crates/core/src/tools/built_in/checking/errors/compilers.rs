//! How compilers and linters print an error.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::{test_programs::PYTEST_PLACE, Problem};
use crate::tools::built_in::patterns::pattern;

/// Errors in one line. Each has a `file`, a `line` and a `message`.
static ONE_LINE: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    [
        // TypeScript and .NET: src/a.ts(1,7): error TS2322: Type ...
        pattern(
            r"^\s*(?<file>[^\s(][^(]*)\((?<line>\d+),\d+\): (?<message>(?:fatal )?(?:error|warning) .+)$",
        ),
        // Maven: [ERROR] /path/A.java:[3,5] cannot find symbol
        pattern(r"^\[(?:ERROR|WARNING)\] (?<file>\S+):\[(?<line>\d+),\d+\] (?<message>.+)$"),
        // Kotlin: e: file:///path/A.kt:3:5 Unresolved reference, or e: /path/A.kt: (3, 5): ...
        pattern(
            r"^[ew]: (?:file://)?(?<file>[^\s:]+):(?: \()?(?<line>\d+)(?:, |:)\d+\)?:? (?<message>.+)$",
        ),
        // Most others: path/a.c:3:5: error: ...
        pattern(
            r"^\s*(?<file>(?:[A-Za-z]:)?[^\s:]+\.\w+):(?<line>\d+)(?::\d+)?: (?<message>\S.*)$",
        ),
    ]
});

/// The first line of an error whose place follows, as Rust and Ruff print it.
static TITLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:(?<level>error|warning)(?:\[\w+\])?: |[A-Z]+\d+ (?:\[\*\] )?)(?<message>.+)$")
});
static PLACE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s*--> (?<file>.+?):(?<line>\d+):\d+$"));

/// ESLint names the file first, and then lists the places in it.
static IN_FILE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^\s+(?<line>\d+):\d+\s+(?<level>error|warning)\s+(?<message>\S.*)$")
});

/// What javac adds in the lines after an error, such as which symbol it cannot find.
static DETAIL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:\[ERROR\])?\s+(?<detail>(?:symbol|location|required|found|reason):\s.+)$")
});

/// Every error of a compiler or linter.
pub(super) fn from_compilers(output: &str) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    let mut title = None;
    let mut file = "";
    for line in output.lines() {
        if PYTEST_PLACE.is_match(line) {
            // Pytest says at the end what is wrong there.
        } else if let Some(found) = ONE_LINE.iter().find_map(|form| form.captures(line)) {
            problems.extend(in_one_line(line, &found));
        } else if let (Some(found), Some(last)) = (DETAIL.captures(line), problems.last_mut()) {
            last.message += &format!(", {}", &found["detail"]);
        } else if let Some(found) = TITLE.captures(line) {
            title = Some(found);
        } else if let Some(place) = PLACE.captures(line) {
            // Without a title it is a second place of the same error.
            problems.extend(title.take().map(|title| {
                let is_warning = title
                    .name("level")
                    .is_some_and(|level| level.as_str() == "warning");
                Problem {
                    is_warning,
                    ..problem(&place["file"], &place, &title["message"])
                }
            }));
        } else if let Some(found) = IN_FILE.captures(line) {
            let is_warning = &found["level"] == "warning";
            problems.push(Problem {
                is_warning,
                ..problem(file, &found, &found["message"])
            });
        } else if !line.starts_with(' ') {
            file = line;
        }
    }
    problems
}

/// `None` for a remark, which belongs to the error before it.
fn in_one_line(line: &str, found: &Captures<'_>) -> Option<Problem> {
    let message = &found["message"];
    let is_warning =
        message.starts_with("warning") || line.starts_with("w: ") || line.starts_with("[WARN");
    (!message.starts_with("note:")).then(|| Problem {
        is_warning,
        ..problem(&found["file"], found, message)
    })
}

fn problem(file: &str, place: &Captures<'_>, message: &str) -> Problem {
    Problem {
        file: file.into(),
        line: place["line"].parse().ok(),
        message: message.trim().into(),
        is_warning: false,
    }
}
