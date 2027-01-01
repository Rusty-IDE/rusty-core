//! The tool that reads a file.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    line_range::{fit, Fitted, LineRange},
    named_code::lines_of,
    parts_about::{choose_by_words, choose_parts, first_lines, quoted, Choice, WHOLE},
};
use crate::{
    protocol::{
        Access, Fact, FilePart, Model, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem,
        WorkspacePath,
    },
    tools::{
        built_in::answers::{file_failed, short},
        FileContent, Files, ToolAbout, TypedTool,
    },
};

/// The most lines when exact lines are asked for.
const MOST_ASKED_FOR: usize = 2_000;

/// Reads a file.
pub struct ReadFile {
    files: Arc<dyn Files>,
    small_model: Option<Arc<dyn Model>>,
}

/// What to read.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadArguments {
    /// The file, relative to the workspace. Or one of a library the project uses: `library:serde/src/lib.rs`,
    /// `library:@types/node/fs.d.ts`, `library:org.slf4j:slf4j-api/org/slf4j/Logger.java`, and with a version
    /// `library:serde@1.0.2/src/lib.rs`.
    path: WorkspacePath,
    /// What you need from a long file: names, behavior, or details. Be precise. Not needed with a name or exact lines.
    request: Option<String>,
    /// The name of a function, method or class, such as `parse` or `Parser.parse`, to read all of it and nothing else.
    name: Option<String>,
    /// The first line to read, counted from 1.
    start_line: Option<usize>,
    /// The last line to read.
    end_line: Option<usize>,
}

impl ReadFile {
    /// Reads these files. The small model chooses the lines of long ones.
    pub fn new(files: Arc<dyn Files>, small_model: Option<Arc<dyn Model>>) -> Self {
        Self { files, small_model }
    }

    async fn choose(&self, arguments: &ReadArguments, lines: &[&str], scope: &RunScope) -> Choice {
        let total = lines.len();
        if arguments.start_line.is_some() || arguments.end_line.is_some() {
            let asked = LineRange {
                from: arguments.start_line.unwrap_or(1),
                to: arguments.end_line.unwrap_or(total),
            };
            return Choice::plain(fit(vec![asked], total, MOST_ASKED_FOR));
        }
        if let Some(name) = &arguments.name {
            return choose_by_name(name, &arguments.path, lines);
        }
        if total <= WHOLE {
            return Choice::plain(first_lines(total));
        }
        match &arguments.request {
            Some(request) => {
                let (model, path) = (self.small_model.as_ref(), arguments.path.as_str());
                with_hint(choose_parts(model, path, request, lines, scope).await)
            }
            None => Choice {
                lines: first_lines(total),
                note: Some(
                    "These are the first lines. For others, say in request what you need, or give start_line and end_line."
                        .into(),
                ),
            },
        }
    }
}

/// The lines of a function, method or class. When there is none, what is most like it.
fn choose_by_name(name: &str, path: &WorkspacePath, lines: &[&str]) -> Choice {
    let total = lines.len();
    match lines_of(name, path.as_str(), &lines.join("\n")) {
        Ok(found) => Choice::plain(fit(found, total, MOST_ASKED_FOR)),
        Err(why) if total <= WHOLE => Choice {
            lines: first_lines(total),
            note: Some(format!("{why} This is the whole file.")),
        },
        Err(why) => with_hint(choose_by_words(name, lines, &format!("{why} "))),
    }
}

/// Tells how to read other lines, when the model has to know something about these.
fn with_hint(choice: Choice) -> Choice {
    let hint = |note| format!("{note} Give start_line and end_line for others.");
    Choice {
        note: choice.note.map(hint),
        ..choice
    }
}

#[async_trait]
impl TypedTool for ReadFile {
    type Arguments = ReadArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("read_file".into()),
            description: format!(
                "Reads a text file. A file of up to {WHOLE} lines comes back whole. For a longer one, say in request \
                 what you need, and you get the parts that matter; ask again more precisely when something is \
                 missing. To read one function, method or class, give its name. For exact lines, such as those a \
                 search found, give start_line and end_line. To read several files, call this several times at once."
            ),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(120)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: ReadArguments, scope: &RunScope) -> ToolOutcome {
        let content = match self.files.read(&arguments.path).await {
            Ok(content) => content,
            Err(error) => return file_failed(&arguments.path, &error),
        };
        let lines: Vec<&str> = content.text.lines().collect();
        let choice = self.choose(&arguments, &lines, scope).await;
        if scope.cancel.is_cancelled() {
            return ToolOutcome::Stopped { facts: Vec::new() };
        }
        if choice.lines.shown.is_empty() && !lines.is_empty() {
            return ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: format!(
                    "There are no such lines: the file has {} lines, and end_line must not be before start_line.",
                    lines.len()
                ),
                facts: Vec::new(),
            };
        }
        ToolOutcome::Done {
            text: show(&arguments.path, &content, &lines, &choice),
            facts: facts(&arguments.path, &content, &lines, &choice.lines),
        }
    }
}

fn show(path: &WorkspacePath, content: &FileContent, lines: &[&str], choice: &Choice) -> String {
    let mut text = vec![format!(
        "File: {} ({} lines, version {})",
        path.as_str(),
        lines.len(),
        short(&content.version)
    )];
    text.extend(quoted(&choice.lines.shown, lines));
    if !choice.lines.left_out.is_empty() {
        let left_out = choice.lines.left_out.iter();
        let ranges: Vec<_> = left_out
            .map(|range| format!("{}-{}", range.from, range.to))
            .collect();
        text.push(format!(
            "[Not shown, because it would be too long: lines {}. Read them with start_line and end_line.]",
            ranges.join(", ")
        ));
    }
    text.extend(choice.note.as_ref().map(|note| format!("[{note}]")));
    text.join("\n")
}

/// One fact for each part that was read.
fn facts(path: &WorkspacePath, content: &FileContent, lines: &[&str], shown: &Fitted) -> Vec<Fact> {
    let fact = |part| Fact::FileRead {
        path: path.clone(),
        version: content.version.clone(),
        part,
    };
    let count: usize = shown.shown.iter().map(|range| range.count()).sum();
    if count == lines.len() {
        return vec![fact(FilePart::Whole)];
    }
    let number = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    let parts = shown.shown.iter().map(|range| FilePart::Lines {
        from: number(range.from),
        to: number(range.to),
    });
    parts.map(fact).collect()
}
