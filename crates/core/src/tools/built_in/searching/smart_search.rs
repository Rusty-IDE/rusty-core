//! Turns a description of code into patterns to search for.

use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    protocol::{Model, RunScope},
    tools::{
        built_in::{request_words::words_of, small_model::ask},
        SearchFor,
    },
};

/// The most patterns of one search. Each one goes through all files.
const MOST_PATTERNS: usize = 6;

/// The answer of the small model.
#[derive(Debug, Deserialize, JsonSchema)]
struct Patterns {
    queries: Vec<Query>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Query {
    pattern: String,
    #[serde(default)]
    regex: bool,
}

/// Asks a small model for patterns, the best first.
pub(super) async fn ask_for_patterns(
    model: &dyn Model,
    request: &str,
    place: &str,
    scope: &RunScope,
) -> Result<Vec<SearchFor>, String> {
    let instructions = format!(
        "You turn a request for code into patterns for a search that looks at one line at a time and ignores case. \
         Answer only with JSON in this form: {{\"queries\":[{{\"pattern\":\"validateConfig\",\"regex\":false}}]}}. Prefer \
         distinctive names of functions, types and methods, parts of error messages, and texts that are likely to be in \
         the lines. Set regex to true only for a simple regular expression that covers several spellings, such as \
         auth(entication)?Error. Give 1 to {MOST_PATTERNS} patterns, the most specific first."
    );
    let question = format!("Request: {request}\nSearched: {place}");
    let answer: Patterns = ask(model, &instructions, question, scope).await?;
    let patterns = answer.queries.into_iter().filter_map(usable);
    let patterns: Vec<_> = patterns.take(MOST_PATTERNS).collect();
    if patterns.is_empty() {
        return Err("it gave no pattern that can be used".into());
    }
    Ok(patterns)
}

fn usable(query: Query) -> Option<SearchFor> {
    let pattern = query.pattern.trim().to_owned();
    if pattern.is_empty() {
        None
    } else if query.regex {
        Regex::new(&pattern).ok()?;
        Some(SearchFor::Pattern(pattern))
    } else {
        Some(SearchFor::Text(pattern))
    }
}

/// The words of the request as patterns, for when no small model helps. The whole request when it has only short or
/// common words.
pub(super) fn words_as_patterns(request: &str) -> Vec<SearchFor> {
    let mut words = words_of(request, MOST_PATTERNS);
    if words.is_empty() {
        words.push(request.trim().into());
    }
    words.into_iter().map(SearchFor::Text).collect()
}
