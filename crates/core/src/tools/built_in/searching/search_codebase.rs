//! The tool that finds code.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use futures::future::try_join_all;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    ranking::best_first,
    smart_search::{ask_for_patterns, words_as_patterns},
};
use crate::{
    protocol::{
        Access, Fact, Model, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath,
    },
    tools::{
        built_in::answers::file_failed, FileError, Files, SearchFor, SearchHit, SearchQuery,
        ToolAbout, TypedTool,
    },
};

/// How many lines come back when the model does not say.
const USUAL: usize = 30;

/// The most lines that come back.
const MOST: usize = 50;

/// The longest answer, in bytes.
const LONGEST_ANSWER: usize = 12_000;

/// The most characters of a line that are shown.
const LONGEST_LINE: usize = 200;

/// The most lines one pattern may find before the ranking. A pattern that finds more says little.
const MOST_FOR_A_PATTERN: usize = 10_000;

/// Finds code that fits a description.
pub struct SearchCodebase {
    files: Arc<dyn Files>,
    small_model: Option<Arc<dyn Model>>,
}

/// What to search for.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchArguments {
    /// The code you look for: names, behavior, error messages or data flow. Name what you know exactly.
    request: String,
    /// The folder or file to search in, or a library the project uses, as `library:serde/src`. Leave it out for the whole
    /// workspace.
    #[serde(default)]
    path: WorkspacePath,
    /// Only files that match this pattern, counted from `path`: `*.ts` or `src/**/*.rs`.
    include: Option<String>,
    /// How many lines to return: 30 when left out, and at most 50.
    max_results: Option<usize>,
}

impl SearchArguments {
    fn query(&self, find: SearchFor) -> SearchQuery {
        SearchQuery {
            find,
            folder: self.path.clone(),
            only: self
                .include
                .iter()
                .map(|include| self.below_path(include))
                .collect(),
            limit: MOST_FOR_A_PATTERN,
        }
    }

    /// The file pattern counted from the folder. Models also count it from the workspace.
    fn below_path(&self, include: &str) -> String {
        let below = include.strip_prefix(self.path.as_str());
        let below = below.and_then(|include| include.strip_prefix('/'));
        below.unwrap_or(include).into()
    }

    /// Where is searched, for people and models.
    fn place(&self) -> String {
        let include = self.include.as_ref();
        let include = include.map(|include| format!(", only {include}"));
        let folder = match self.path.as_str() {
            "." => "the workspace",
            folder => folder,
        };
        format!("{folder}{}", include.unwrap_or_default())
    }
}

impl SearchCodebase {
    /// Searches these files. The small model turns a request into patterns.
    pub fn new(files: Arc<dyn Files>, small_model: Option<Arc<dyn Model>>) -> Self {
        Self { files, small_model }
    }

    /// The patterns to search for, and a note when the small model did not help.
    async fn patterns(
        &self,
        arguments: &SearchArguments,
        scope: &RunScope,
    ) -> (Vec<SearchFor>, Option<String>) {
        let request = &arguments.request;
        let Some(model) = &self.small_model else {
            return (words_as_patterns(request), None);
        };
        match ask_for_patterns(model.as_ref(), request, &arguments.place(), scope).await {
            Ok(patterns) => (patterns, None),
            Err(problem) => {
                let note = format!("[The small model did not help: {problem}. These lines have words of the request.]");
                (words_as_patterns(request), Some(note))
            }
        }
    }

    /// Searches for all patterns at the same time.
    async fn find(
        &self,
        arguments: &SearchArguments,
        patterns: Vec<SearchFor>,
        scope: &RunScope,
    ) -> Result<Vec<SearchHit>, FileError> {
        let queries: Vec<_> = patterns
            .into_iter()
            .map(|find| arguments.query(find))
            .collect();
        let searches = queries.iter().map(|query| self.files.search(query, scope));
        Ok(best_first(try_join_all(searches).await?))
    }
}

#[async_trait]
impl TypedTool for SearchCodebase {
    type Arguments = SearchArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("search_codebase".into()),
            description: "Finds the code that fits a description. Returns the best lines with file and line number, for \
                          read_file. When something is missing, search again with a more precise description or in \
                          another folder. Leaves out what Git ignores, dependencies, build results and hidden folders."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(120)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: SearchArguments, scope: &RunScope) -> ToolOutcome {
        if arguments.request.trim().is_empty() {
            return ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: "request is empty. Describe the code you look for.".into(),
                facts: Vec::new(),
            };
        }
        let (patterns, note) = self.patterns(&arguments, scope).await;
        let hits = match self.find(&arguments, patterns, scope).await {
            Ok(hits) => hits,
            Err(error) => return file_failed(&arguments.path, &error),
        };
        let mut text = show(&arguments, &hits);
        text.extend(note);
        ToolOutcome::Done {
            text: text.join("\n"),
            facts: vec![Fact::Searched {
                text: arguments.request,
            }],
        }
    }
}

fn show(arguments: &SearchArguments, hits: &[SearchHit]) -> Vec<String> {
    let place = arguments.place();
    if hits.is_empty() {
        let next = "Describe other names or behavior, or search in a larger folder.";
        return vec![format!("Nothing found in {place}. {next}")];
    }
    let limit = arguments.max_results.unwrap_or(USUAL).clamp(1, MOST);
    let mut room = LONGEST_ANSWER;
    let fits = |line: &String| {
        let fits = line.len() < room;
        room = room.saturating_sub(line.len());
        fits
    };
    let lines: Vec<_> = hits
        .iter()
        .take(limit)
        .map(show_hit)
        .take_while(fits)
        .collect();
    let title = format!(
        "Found in {place}, best first ({} of {}). The match with the request is a guess:",
        lines.len(),
        hits.len()
    );
    std::iter::once(title).chain(lines).collect()
}

fn show_hit(hit: &SearchHit) -> String {
    let text: String = hit.text.trim().chars().take(LONGEST_LINE).collect();
    format!("{}:{} | {text}", hit.path.as_str(), hit.line)
}
