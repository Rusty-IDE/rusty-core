//! The tool that reads logs.

use std::{
    fs::File,
    io::{self, BufRead, BufReader, Cursor, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use async_trait::async_trait;
use flate2::read::MultiGzDecoder;
use regex::{Regex, RegexBuilder};
use schemars::JsonSchema;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use super::{
    entries::{Entries, Entry, Level},
    groups::Groups,
    times::Between,
};
use crate::{
    protocol::{Access, RunScope, Timeout, ToolName, ToolOutcome, ToolProblem, WorkspacePath},
    tools::{
        built_in::{project_file::inside, reading::LineRange, running::line_cut},
        KeptOutputs, ToolAbout, TypedTool,
    },
};

/// The longest answer, in bytes.
const LONGEST_ANSWER: usize = 24_000;

/// The most entries that are kept for an answer. More would not fit.
const MOST_FOUND: usize = 500;

/// Reads the logs of a project, and what programs printed.
pub struct ReadLog {
    project: Arc<Path>,
    outputs: Arc<KeptOutputs>,
}

/// What to read.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogArguments {
    /// The log, relative to the workspace. It can end with .gz.
    path: Option<WorkspacePath>,
    /// In place of path: the number of a long output that was shortened.
    output: Option<u32>,
    /// Only what was written at this time or later: `2026-12-31 14:05`, or only `14:05`, as the clock of the log goes.
    from: Option<String>,
    /// Only what was written until this time.
    to: Option<String>,
    /// How bad it must be. Warnings and errors when left out.
    level: Option<Level>,
    /// Show every entry that matches this regular expression, in any case, and not only each kind once.
    find: Option<String>,
    /// Show exactly these lines, such as those before an error. Leave out the others with it.
    lines: Option<LineRange>,
}

/// How entries are chosen.
struct Wanted {
    between: Between,
    level: Level,
    find: Option<Regex>,
}

type Lines = Box<dyn Iterator<Item = io::Result<String>>>;

impl ReadLog {
    /// Reads logs in this folder, and these outputs.
    pub fn new(project: Arc<Path>, outputs: Arc<KeptOutputs>) -> Self {
        Self { project, outputs }
    }

    /// The name of the log, and what gives its lines.
    fn log(&self, arguments: &LogArguments, scope: &RunScope) -> Result<(String, Source), String> {
        match (&arguments.path, arguments.output) {
            (Some(path), None) => {
                let file = inside(&self.project, path)?;
                Ok((path.as_str().into(), Source::File(file)))
            }
            (None, Some(number)) => {
                let output = self.outputs.get(scope.conversation, number);
                let output = output.ok_or_else(|| format!("There is no output {number}."))?;
                Ok((output.origin, Source::Text(output.text)))
            }
            _ => Err("Say either path or output.".into()),
        }
    }
}

#[async_trait]
impl TypedTool for ReadLog {
    type Arguments = LogArguments;

    fn about(&self) -> ToolAbout {
        ToolAbout {
            name: ToolName("read_log".into()),
            description: "Reads a log of any size. It shows each kind of error and warning once, with how often it came, when it \
                          came first and last, and an example with its stack. Begin with that, then look with lines at what \
                          came before the first one. The earliest error is mostly closer to the cause than the most \
                          frequent one."
                .into(),
            access: vec![Access::ReadFiles],
            extra_access: Vec::new(),
            timeout: Timeout::After(Duration::from_secs(5 * 60)),
            old_names: Vec::new(),
        }
    }

    async fn run(&self, arguments: LogArguments, scope: &RunScope) -> ToolOutcome {
        let log = self.log(&arguments, scope);
        let cancel = scope.cancel.clone();
        let work = tokio::task::spawn_blocking(move || {
            let (name, source) = log?;
            read(&name, source, arguments, &cancel)
        });
        let read = work.await;
        match read.unwrap_or_else(|crash| Err(format!("It could not be read: {crash}."))) {
            _ if scope.cancel.is_cancelled() => ToolOutcome::Stopped { facts: Vec::new() },
            Ok(text) => ToolOutcome::Done {
                text,
                facts: Vec::new(),
            },
            Err(text) => ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text,
                facts: Vec::new(),
            },
        }
    }
}

/// Where the lines come from.
enum Source {
    File(PathBuf),
    Text(Arc<str>),
}

impl Source {
    /// Its lines. What is no text in them is replaced.
    fn lines(self) -> io::Result<Lines> {
        let reader: Box<dyn Read> = match self {
            Self::Text(text) => Box::new(Cursor::new(text.as_bytes().to_vec())),
            Self::File(path) => {
                let file = File::open(&path)?;
                if path.extension().is_some_and(|end| end == "gz") {
                    Box::new(MultiGzDecoder::new(file))
                } else {
                    Box::new(file)
                }
            }
        };
        let lines = BufReader::new(reader).split(b'\n');
        Ok(Box::new(lines.map(|line| {
            let line = String::from_utf8_lossy(&line?).into_owned();
            Ok(line.trim_end_matches('\r').to_owned())
        })))
    }
}

fn read(
    name: &str,
    source: Source,
    arguments: LogArguments,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let problem = |error: io::Error| format!("{name}: {error}");
    let lines = source.lines().map_err(problem)?;
    let cancelled = cancel.clone();
    let lines = lines.take_while(move |_| !cancelled.is_cancelled());
    if let Some(range) = arguments.lines {
        let lines = (1..).zip(lines).skip(range.from.saturating_sub(1));
        let lines = lines.take_while(|(number, _)| *number <= range.to);
        let lines = lines.map(|(number, line)| Ok(format!("{number}: {}", line_cut(&line?))));
        return Ok(format!(
            "{name}:\n{}",
            as_many_as_fit(lines).map_err(problem)?
        ));
    }
    let find = arguments.find.as_deref().map(|find| {
        let find = RegexBuilder::new(find).case_insensitive(true).build();
        find.map_err(|error| format!("find is no regular expression: {error}"))
    });
    let find = find.transpose()?;
    let usual = if find.is_some() {
        Level::Any
    } else {
        Level::Warning
    };
    let wanted = Wanted {
        between: Between::new(arguments.from, arguments.to)?,
        level: arguments.level.unwrap_or(usual),
        find,
    };
    let mut entries = Entries::new(lines);
    let text = wanted.summary(&mut entries).map_err(problem)?;
    Ok(format!("{name}, {} lines. {text}", entries.read))
}

/// What was read so far.
#[derive(Default)]
struct Seen {
    first: Option<String>,
    last: Option<String>,
    errors: usize,
    warnings: usize,
    /// How many entries fit.
    fitting: usize,
    /// Each kind, when nothing certain is looked for.
    groups: Groups,
    /// The entries themselves, when something is.
    found: Vec<String>,
}

impl Wanted {
    fn summary(
        &self,
        entries: &mut Entries<impl Iterator<Item = io::Result<String>>>,
    ) -> io::Result<String> {
        let mut seen = Seen::default();
        for entry in entries {
            let entry = entry?;
            if self.between.holds(entry.time.as_deref()) {
                self.look_at(entry, &mut seen);
            }
        }
        seen.text()
    }

    fn look_at(&self, entry: Entry, seen: &mut Seen) {
        if entry.time.is_some() {
            seen.first = seen.first.take().or_else(|| entry.time.clone());
            seen.last.clone_from(&entry.time);
        }
        seen.errors += usize::from(entry.level == Level::Error);
        seen.warnings += usize::from(entry.level == Level::Warning);
        let find = self.find.as_ref();
        if entry.level < self.level || !find.is_none_or(|find| find.is_match(&entry.text)) {
            return;
        }
        seen.fitting += 1;
        if find.is_none() {
            seen.groups.add(entry);
        } else if seen.found.len() < MOST_FOUND {
            let text = line_cut(&entry.text);
            seen.found.push(format!("{}: {text}", entry.line));
        }
    }
}

impl Seen {
    fn text(self) -> io::Result<String> {
        let when = self.first.zip(self.last);
        let when = when.map(|(first, last)| format!("From {first} to {last}: "));
        let (errors, warnings, fitting) = (self.errors, self.warnings, self.fitting);
        let about = format!(
            "{}{errors} errors and {warnings} warnings",
            when.unwrap_or_default()
        );
        Ok(if fitting == 0 {
            format!("{about}. Nothing in it fits. Show other entries with level any, with find or with lines.")
        } else if self.found.is_empty() {
            format!("{about}. Each kind once:\n\n{}", self.groups.text())
        } else {
            let found = as_many_as_fit(self.found.into_iter().map(Ok))?;
            format!("{about}. {fitting} entries match:\n{found}")
        })
    }
}

/// The first of these parts that fit into an answer.
fn as_many_as_fit(parts: impl Iterator<Item = io::Result<String>>) -> io::Result<String> {
    let mut text = String::new();
    for part in parts {
        let part = part?;
        if text.len() + part.len() > LONGEST_ANSWER {
            text += "[There is more. Ask for less at once.]";
            break;
        }
        text += &part;
        text.push('\n');
    }
    Ok(text.trim_end().into())
}
