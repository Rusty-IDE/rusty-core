//! Finds errors in the output of a program we do not know.

use std::sync::LazyLock;

use regex::Regex;

use super::Problem;
use crate::tools::built_in::patterns::pattern;

/// What names a file and a line: `lib/a.ex:12`, `a.php on line 12`, `File "a.py", line 12`, `a.pas(12`.
static PLACE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?<file>(?:[A-Za-z]:)?[\w@~.+/\\-]*[\w-]\.[A-Za-z]\w*)(?:"?:|"?, line | on line |\()(?<line>\d+)\b"#,
    )
});

/// Every file and line that is named, with the text around it. Nobody can say here which of them is an error, so a
/// stack trace gives several.
pub(super) fn anywhere(output: &str) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut before = "";
    for line in output.lines() {
        if let Some(found) = PLACE.captures(line) {
            let place = found.get(0).map_or("", |place| place.as_str());
            let around = line.replacen(place, "", 1);
            let says_something = around
                .chars()
                .filter(|letter| letter.is_alphabetic())
                .count()
                > 5;
            let message = if says_something { line } else { before };
            problems.push(Problem {
                file: found["file"].into(),
                line: found["line"].parse().ok(),
                message: message.trim().into(),
                is_warning: false,
            });
        }
        if !line.trim().is_empty() {
            before = line;
        }
    }
    problems
}
