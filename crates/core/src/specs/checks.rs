//! The commands that prove a task.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::Task;

/// A command, and where it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskCheck {
    /// One that needs a shell brings it along, because nothing else would run it in one. On Windows there has to be one.
    pub command: String,
    /// The full path.
    pub folder: PathBuf,
}

/// Words and signs that only a shell understands.
const FOR_A_SHELL: [char; 8] = ['&', '|', ';', '<', '>', '*', '$', '~'];

impl Task {
    /// The commands in its line `Check:`, such as `` Check: `npm test` in web and `cargo test` ``. What follows other words is a
    /// remark, such as "shows `ok`". Folders begin in `base`.
    pub fn checks(&self, base: &Path) -> Vec<TaskCheck> {
        let mut rest = self.line_of("check:").unwrap_or_default();
        let mut checks = Vec::new();
        while let Some((before, after)) = rest.split_once('`') {
            let joins = |word: &&str| before.trim_end().ends_with(*word);
            let goes_on = checks.is_empty() || ["and", "then", ","].iter().any(joins);
            let Some((command, after)) = after.split_once('`').filter(|_| goes_on) else {
                break;
            };
            let (folder, after) = folder_after(after, base);
            checks.push(TaskCheck {
                command: with_shell(command),
                folder,
            });
            rest = after;
        }
        checks
    }
}

/// The folder behind a command, and what follows it. The word "in" can also begin a remark.
fn folder_after<'a>(text: &'a str, base: &Path) -> (PathBuf, &'a str) {
    let named = text.strip_prefix(" in ").and_then(|text| {
        let text = text.strip_prefix('`').unwrap_or(text);
        let is_end = |letter: char| letter.is_whitespace() || "`,;".contains(letter);
        let (name, rest) = text.split_at(text.find(is_end).unwrap_or(text.len()));
        let folder = base.join(name.trim_end_matches('.'));
        let rest = rest.strip_prefix('`').unwrap_or(rest);
        folder.is_dir().then_some((folder, rest))
    });
    named.unwrap_or((base.into(), text))
}

fn with_shell(command: &str) -> String {
    let first = command.split(' ').next();
    let sets_a_value = first.is_some_and(|word| word.contains('='));
    if sets_a_value || command.contains(FOR_A_SHELL) {
        format!("sh -c '{}'", command.replace('\'', r"'\''"))
    } else {
        command.into()
    }
}

/// The program and its arguments. `None` for a command that cannot be read.
pub(crate) fn as_command(command: &str) -> Option<(String, Vec<String>)> {
    let mut words = shlex::split(command)?.into_iter();
    Some((words.next()?, words.collect()))
}

/// The folder in which the paths of the tasks begin: the place, or the folder in it where most of their files are. Many projects
/// keep the specs beside the folder with the code.
pub fn base_of(place: &Path, tasks: &[Task]) -> PathBuf {
    let files: Vec<_> = tasks.iter().flat_map(Task::files).collect();
    let found = |folder: &Path| {
        let files = files.iter();
        files.filter(|file| folder.join(file.path).exists()).count()
    };
    let mut best = (found(place), place.to_owned());
    let inside = fs::read_dir(place).into_iter().flatten().flatten();
    for folder in inside.map(|one| one.path()).filter(|path| path.is_dir()) {
        let found = found(&folder);
        if found > best.0 {
            best = (found, folder);
        }
    }
    best.1
}
