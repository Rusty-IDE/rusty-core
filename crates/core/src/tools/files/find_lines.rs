//! Finds lines in texts. Does not know where the texts come from.

use regex::{Regex, RegexBuilder};
use tokio_util::sync::CancellationToken;

use super::{FileError, SearchFor, SearchHit, SearchQuery, SearchResult};
use crate::protocol::WorkspacePath;

/// The most characters of a line that are returned. Generated files can have a single line of a megabyte.
const LONGEST_LINE: usize = 500;

/// How much of a long line is shown before the find.
const LEAD: usize = 100;

/// Every line that matches, up to the limit of the query, and how many more there are.
pub(super) fn find_lines(
    texts: impl Iterator<Item = (WorkspacePath, String)>,
    query: &SearchQuery,
    cancel: &CancellationToken,
) -> Result<SearchResult, FileError> {
    let wanted = matcher(&query.find)?;
    let mut found = SearchResult {
        hits: Vec::new(),
        left_out: 0,
    };
    for (path, text) in texts {
        if cancel.is_cancelled() {
            return Err(FileError::Cancelled);
        }
        for (number, line) in (1..).zip(text.lines()) {
            let Some(place) = wanted.find(line) else {
                continue;
            };
            if found.hits.len() == query.limit {
                found.left_out += 1;
                continue;
            }
            found.hits.push(SearchHit {
                path: path.clone(),
                line: number,
                text: shorten(line, place.start()),
            });
        }
    }
    Ok(found)
}

fn matcher(find: &SearchFor) -> Result<Regex, FileError> {
    let pattern = match find {
        SearchFor::Text(text) => regex::escape(text),
        SearchFor::Pattern(pattern) => pattern.clone(),
    };
    let regex = RegexBuilder::new(&pattern).case_insensitive(true).build();
    regex.map_err(|error| FileError::BadPattern(error.to_string()))
}

/// The part of a long line around the find.
fn shorten(line: &str, find: usize) -> String {
    let length = line.chars().count();
    if length <= LONGEST_LINE {
        return line.into();
    }
    let start = line[..find].chars().count().saturating_sub(LEAD);
    let part: String = line.chars().skip(start).take(LONGEST_LINE).collect();
    let before = if start > 0 { "…" } else { "" };
    let after = if start + LONGEST_LINE < length {
        "…"
    } else {
        ""
    };
    format!("{before}{part}{after}")
}
