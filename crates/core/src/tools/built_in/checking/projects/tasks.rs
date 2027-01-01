//! Reads the names a project gives its own commands.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::{project::CheckKind, technology::TaskList};
use crate::tools::built_in::patterns::pattern;

/// A command that a project names itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Its name.
    pub name: String,
    /// What it runs. Empty when the file is not read that far.
    pub runs: String,
}

static MAKE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?m)^([A-Za-z0-9][\w.-]*)[ \t]*::?(?:[^=]|$)"));
static JUST: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?m)^@?([A-Za-z0-9][\w-]*)(?:[ \t][^:\n]*)?:(?:[^=]|$)"));

/// The names that mean a check, the best first.
fn names(kind: CheckKind, list: TaskList) -> &'static [&'static str] {
    // In package.json a script `check` can also correct files.
    let is_json = matches!(list, TaskList::Scripts | TaskList::Tasks);
    match kind {
        CheckKind::Compile if is_json => &["typecheck", "type-check", "check-types", "tsc"],
        CheckKind::Compile => &["typecheck", "type-check", "check"],
        CheckKind::Lint => &["lint", "lint:check", "eslint"],
        CheckKind::Test => &["test", "tests", "test:unit", "unit", "verify", "ci"],
        CheckKind::Build => &["build", "compile", "all"],
        // Not `format`, which usually changes the files.
        CheckKind::Format => &[
            "format:check",
            "format-check",
            "check:format",
            "check-format",
            "prettier:check",
        ],
        CheckKind::FixLint => &["lint:fix", "lint-fix", "fix:lint", "fix"],
        CheckKind::FixFormat => &[
            "format:fix",
            "format:write",
            "prettier:write",
            "format",
            "fmt",
        ],
        // A package manager runs a script `install` by itself. `make install` puts the product into the system.
        CheckKind::Install if is_json => &[],
        CheckKind::Install => &["deps", "dependencies"],
    }
}

/// The task for a check, if the file has one.
pub fn task_for(kind: CheckKind, list: TaskList, text: &str) -> Option<Task> {
    let tasks = tasks(list, text);
    let named = |name: &&str| tasks.iter().find(|task| task.name == *name);
    let task = names(kind, list).iter().find_map(named)?;
    // What `npm init` writes.
    (!task.runs.contains("no test specified")).then(|| task.clone())
}

fn tasks(list: TaskList, text: &str) -> Vec<Task> {
    match list {
        TaskList::Scripts => from_json(text, "scripts"),
        TaskList::Tasks => from_json(text, "tasks"),
        TaskList::Make => found(&MAKE, text),
        TaskList::Just => found(&JUST, text),
        TaskList::Taskfile => from_yaml(text),
    }
}

fn from_json(text: &str, key: &str) -> Vec<Task> {
    let file: Value = serde_json::from_str(text).unwrap_or_default();
    let tasks = file[key].as_object().into_iter().flatten();
    let task = |(name, runs): (&String, &Value)| Task {
        name: name.clone(),
        runs: runs
            .as_str()
            .map_or_else(|| runs.to_string(), str::to_owned),
    };
    tasks.map(task).collect()
}

fn found(name: &Regex, text: &str) -> Vec<Task> {
    name.captures_iter(text)
        .map(|found| named(&found[1]))
        .collect()
}

/// The names directly below `tasks:`. Reads only as much YAML as that needs.
fn from_yaml(text: &str) -> Vec<Task> {
    let after = text.lines().skip_while(|line| line.trim_end() != "tasks:");
    let below: Vec<_> = after
        .skip(1)
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .take_while(|line| line.starts_with(' '))
        .collect();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let first = below.first().map_or(0, |line| indent(line));
    let names = below.iter().filter(|line| indent(line) == first);
    let name = |line: &&str| {
        Some(named(
            line.trim().strip_suffix(':')?.trim_matches(['"', '\'']),
        ))
    };
    names.filter_map(name).collect()
}

fn named(name: &str) -> Task {
    Task {
        name: name.into(),
        runs: String::new(),
    }
}
