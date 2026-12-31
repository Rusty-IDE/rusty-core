//! What programs print that find files or lines. Every line begins with the path again, so it is named only once.
//!
//! Nothing is left out here.

use std::sync::LazyLock;

use regex::Regex;

use crate::tools::built_in::patterns::pattern;

/// `src/main.rs:12:fn main() {`
static FOUND_LINE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([^:\s][^:]*):(\d+):(.*)$"));

/// How many names are in one line.
const NAMES: usize = 10;

/// The lines that were found below the name of their file, or the files below the name of their folder.
pub(super) fn shorten(output: &str) -> String {
    let lines: Vec<_> = output.lines().filter(|line| !line.is_empty()).collect();
    by_file(&lines).unwrap_or_else(|| by_folder(&lines))
}

/// `None` when a line is something else, such as a line around the find.
fn by_file(lines: &[&str]) -> Option<String> {
    let mut grouped = Vec::new();
    let mut file = "";
    for line in lines {
        let (_, [path, number, text]) = FOUND_LINE.captures(line)?.extract();
        if path != file {
            grouped.push(path.to_owned());
            file = path;
        }
        grouped.push(format!("  {number}: {text}"));
    }
    Some(grouped.join("\n"))
}

fn by_folder(paths: &[&str]) -> String {
    let split = |path: &&str| path.rfind('/').map_or(0, |slash| slash + 1);
    let mut grouped = Vec::new();
    for together in paths.chunk_by(|one, next| one[..split(one)] == next[..split(next)]) {
        let folder = split(&together[0]);
        grouped.push(together[0][..folder].to_owned());
        let names: Vec<_> = together.iter().map(|path| &path[folder..]).collect();
        let lines = names.chunks(NAMES);
        grouped.extend(lines.map(|names| format!("  {}", names.join("  "))));
    }
    grouped.join("\n")
}
