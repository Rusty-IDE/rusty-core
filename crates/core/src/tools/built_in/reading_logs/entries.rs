//! Puts the lines of a log together that belong to one entry.

use std::{io, sync::LazyLock};

use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::times::{time_in, time_of};
use crate::tools::built_in::patterns::pattern;

/// How much of an entry is kept, in bytes. A stack can have thousands of lines.
const KEPT: usize = 4_000;

/// How bad it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Level {
    /// Everything, also lines that name no level.
    Any,
    /// Only what may be a problem.
    Warning,
    /// Only errors.
    Error,
}

static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"\b(?P<error>FATAL|CRITICAL|PANIC|ERROR|SEVERE|ALERT|EMERG)\b",
        r"|\b(?P<warning>WARN|WARNING)\b",
        r"|\b(?P<other>INFO|NOTICE|DEBUG|TRACE)\b",
        // nginx, logfmt
        r"|(?:\[|level=)(?P<error2>error|crit|fatal|alert|emerg|panic)\b",
        r"|(?:\[|level=)(?P<warning2>warn|warning)\b",
        r"|(?:\[|level=)(?P<other2>info|notice|debug|trace)\b",
    ))
});

/// An error that says no level.
static ERROR: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^(?:Traceback \(most recent call last\)|Exception in thread|(?:[\w$]+\.)*\w*(?:Error|Exception)\b|thread '.*' .*panicked at|panic:|(?i:error|fatal):)",
    )
});

/// One entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    /// Its first line, counted from 1.
    pub line: usize,
    pub time: Option<String>,
    pub level: Level,
    pub text: String,
}

/// The entries of a log, one after the other.
pub(super) struct Entries<L> {
    lines: L,
    /// How many lines were read.
    pub read: usize,
    /// The one that may go on.
    open: Option<Entry>,
}

impl<L: Iterator<Item = io::Result<String>>> Entries<L> {
    pub fn new(lines: L) -> Self {
        Self {
            lines,
            read: 0,
            open: None,
        }
    }
}

impl<L: Iterator<Item = io::Result<String>>> Iterator for Entries<L> {
    type Item = io::Result<Entry>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let line = match self.lines.next() {
                Some(Ok(line)) => line,
                Some(Err(error)) => return Some(Err(error)),
                None => return self.open.take().map(Ok),
            };
            self.read += 1;
            let entry = entry(self.read, line);
            match &mut self.open {
                Some(open) if goes_on(open, &entry) => {
                    if open.text.len() < KEPT {
                        open.text.push('\n');
                        open.text += &entry.text;
                    }
                    open.level = open.level.max(entry.level);
                }
                open => {
                    if let Some(ended) = open.replace(entry) {
                        return Some(Ok(ended));
                    }
                }
            }
        }
    }
}

/// Whether a line belongs to the entry before it.
fn goes_on(open: &Entry, line: &Entry) -> bool {
    let text = &line.text;
    if line.time.is_some() || text.starts_with('{') {
        return false;
    }
    let in_stack = text.starts_with("Caused by") || text.starts_with("... ");
    // The message of a Python error is under its stack.
    let ends_stack = open.text.contains("Traceback (most recent call last)")
        && open
            .text
            .lines()
            .last()
            .is_some_and(|last| last.starts_with(' '));
    open.time.is_some()
        || text.trim().is_empty()
        || text.starts_with([' ', '\t', '}', ')'])
        || in_stack
        || ends_stack
}

fn entry(line: usize, text: String) -> Entry {
    if let Some(entry) = json_entry(line, &text) {
        return entry;
    }
    let found = LEVEL.captures(&text);
    let is = |names: [&str; 2]| {
        let named = |name: &&str| {
            found
                .as_ref()
                .is_some_and(|found| found.name(name).is_some())
        };
        names.iter().any(named)
    };
    let level = if is(["error", "error2"]) || (found.is_none() && ERROR.is_match(&text)) {
        Level::Error
    } else if is(["warning", "warning2"]) {
        Level::Warning
    } else {
        Level::Any
    };
    Entry {
        line,
        time: time_in(&text),
        level,
        text,
    }
}

/// An entry that is a JSON object, with the names that usual libraries give its fields.
fn json_entry(line: usize, text: &str) -> Option<Entry> {
    let fields: Value = text
        .starts_with('{')
        .then(|| serde_json::from_str(text).ok())??;
    let field = |names: &[&str]| names.iter().find_map(|name| fields.get(name));
    let level = field(&["level", "severity", "lvl", "log.level"]);
    let level = match level {
        // Pino counts: 40 is a warning, and 50 an error.
        Some(Value::Number(number)) if number.as_u64() >= Some(50) => Level::Error,
        Some(Value::Number(number)) if number.as_u64() >= Some(40) => Level::Warning,
        Some(Value::String(name)) => match name.to_lowercase().as_str() {
            "error" | "fatal" | "critical" | "panic" | "alert" | "emergency" => Level::Error,
            "warn" | "warning" => Level::Warning,
            _ => Level::Any,
        },
        _ => Level::Any,
    };
    let message = field(&["msg", "message", "event"]).and_then(Value::as_str);
    let problem = field(&["err", "error", "exception", "stack"]);
    let problem = problem.map(|problem| {
        let stack = problem.get("stack").or(problem.get("message"));
        let text = stack.unwrap_or(problem);
        text.as_str().map_or_else(|| text.to_string(), Into::into)
    });
    let parts = [message.map(Into::into), problem];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    Some(Entry {
        line,
        time: field(&["time", "timestamp", "@timestamp", "ts", "datetime"]).and_then(time_of),
        level,
        text: if parts.is_empty() {
            text.into()
        } else {
            parts.join("\n")
        },
    })
}
