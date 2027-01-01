//! What is done with the output of every program.

use std::sync::LazyLock;

use regex::Regex;

use crate::tools::built_in::patterns::pattern;

/// The most characters of a line.
const LONGEST_LINE: usize = 2_000;

/// How many equal lines in a row are shown as one.
const MANY: usize = 3;

/// An output with more lines than this is cut to its start and its end.
const MOST_LINES: usize = 300;

/// How many lines of the start are kept. They say what was done.
const START: usize = 50;

/// How many lines of the end are kept. Errors and summaries are there.
const END: usize = 200;

/// The most bytes of an answer.
const LONGEST: usize = 32_000;

/// Colours, cursor movements and window titles.
static CONTROLS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\x1b(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-Z\\-_])")
});

/// The output as a person sees it: without colours, and with progress that was drawn over itself shown once.
pub(in crate::tools::built_in) fn as_on_screen(output: &str) -> String {
    let plain = CONTROLS.replace_all(output, "").replace("\r\n", "\n");
    if plain.contains('\r') {
        changed_lines(&plain, last_drawn)
    } else {
        plain
    }
}

/// What is left of a line that was drawn several times.
fn last_drawn(line: &str) -> String {
    let drawn = line.rsplit('\r').find(|text| !text.is_empty());
    drawn.unwrap_or_default().into()
}

/// Equal lines in a row become one line and their number.
pub(super) fn repeats_counted(output: &str) -> String {
    let lines: Vec<_> = output.split('\n').collect();
    let mut kept = Vec::new();
    for equal in lines.chunk_by(|one, next| one == next) {
        if equal.len() >= MANY && !equal[0].trim().is_empty() {
            kept.push(equal[0].to_owned());
            kept.push(format!("[{} times]", equal.len()));
        } else {
            kept.extend(equal.iter().map(|line| (*line).to_owned()));
        }
    }
    kept.join("\n")
}

/// Every line, cut where it gets too long.
pub(super) fn long_lines_cut(output: &str) -> String {
    changed_lines(output, line_cut)
}

/// A line, cut where it gets too long.
pub(in crate::tools::built_in) fn line_cut(line: &str) -> String {
    match line.char_indices().nth(LONGEST_LINE) {
        None => line.into(),
        Some((end, _)) => {
            let more = line[end..].chars().count();
            format!("{}… [{more} more characters]", &line[..end])
        }
    }
}

/// The start and the end of an output with very many lines.
pub(super) fn start_and_end(output: &str) -> String {
    let lines: Vec<_> = output.lines().collect();
    if lines.len() <= MOST_LINES {
        return output.into();
    }
    let end = lines.len() - END;
    let left_out = format!("[{} lines left out]", end - START);
    [&lines[..START], &[left_out.as_str()], &lines[end..]]
        .concat()
        .join("\n")
}

/// The last lines that fit into an answer.
pub(super) fn the_end(output: &str) -> String {
    if output.len() <= LONGEST {
        return output.into();
    }
    let mut start = output.len() - LONGEST;
    while !output.is_char_boundary(start) {
        start += 1;
    }
    let end = &output[start..];
    let whole_lines = end.split_once('\n').map_or(end, |(_, lines)| lines);
    format!("[the start is left out]\n{whole_lines}")
}

fn changed_lines(output: &str, change: impl Fn(&str) -> String) -> String {
    let lines: Vec<_> = output.split('\n').map(change).collect();
    lines.join("\n")
}
