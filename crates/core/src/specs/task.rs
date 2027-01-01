//! The tasks of a change, in its `tasks.md`.
//!
//! A task is a line such as `- [ ] **T1** Add the button. R1 (C1, C2)`, with what to do in the lines below, which are indented.

use std::collections::BTreeSet;

use super::numbers::numbers_in;

/// Something to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The heading it is below.
    pub phase: String,
    /// All that follows the box, as it is in the file.
    pub line: String,
    /// Its box is ticked.
    pub is_done: bool,
    /// How to do it, as Markdown.
    pub about: String,
}

/// A file that a task changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskFile<'a> {
    /// From the folder in which the files of the tasks begin.
    pub path: &'a str,
    /// The task makes it.
    pub is_new: bool,
}

impl Task {
    /// The line for people, without the marks of Markdown.
    pub fn title(&self) -> String {
        self.line.replace("**", "").replace('`', "")
    }

    /// What others call it, such as `T1`. Empty when it has no name.
    pub fn id(&self) -> &str {
        let marked = self.line.strip_prefix("**");
        marked
            .and_then(|line| line.split_once("**"))
            .map_or("", |(id, _)| id.trim())
    }

    /// The numbers of the criteria it fulfils: 1, 2 and 4 for `R1 (C1, C2), R2 (C4)`.
    pub fn criteria(&self) -> BTreeSet<u32> {
        let mut groups = self.line.split('(').peekable();
        let mut found = BTreeSet::new();
        while let (Some(before), Some(group)) = (groups.next(), groups.peek()) {
            let word = before.split_whitespace().last().unwrap_or_default();
            let word = word.trim_start_matches(|letter: char| !letter.is_alphanumeric());
            let number = word.strip_prefix('R').unwrap_or_default();
            if number.parse::<u32>().is_ok() {
                let inside = group.split(')').next().unwrap_or_default();
                found.extend(numbers_in(inside, 'C'));
            }
        }
        found
    }

    /// The tasks that have to be done before.
    pub fn after(&self) -> Vec<&str> {
        let (_, after) = self.line.rsplit_once(" after ").unwrap_or_default();
        let words = after
            .split([',', ' '])
            .map(|word| word.trim_matches(['*', '.']));
        let is_id = |word: &&str| {
            let number = word.strip_prefix('T').unwrap_or_default();
            number.starts_with(|digit: char| digit.is_ascii_digit())
        };
        words.filter(is_id).collect()
    }

    /// The files it changes, as they are written there.
    pub fn files(&self) -> Vec<TaskFile<'_>> {
        let line = self.line_of("files:").unwrap_or_default();
        let mut parts = line.split('`').skip(1);
        let mut files = Vec::new();
        while let Some(path) = parts.next() {
            let after = parts.next().unwrap_or_default();
            files.push(TaskFile {
                path,
                is_new: after.trim_start().starts_with("(new"),
            });
        }
        files
    }

    /// What follows a word at the beginning of a line.
    pub(super) fn line_of(&self, word: &str) -> Option<&str> {
        self.about.lines().find_map(|line| {
            let begins = line.get(..word.len())?.eq_ignore_ascii_case(word);
            begins.then(|| &line[word.len()..])
        })
    }

    /// All of them, in the order of the file.
    pub fn read(text: &str) -> Vec<Self> {
        let mut tasks = Vec::<Self>::new();
        let mut phase = "";
        for line in text.lines() {
            if let Some(heading) = line.strip_prefix("## ") {
                phase = heading.trim();
            } else if let Some((is_done, task)) = box_of(line) {
                tasks.push(Self {
                    phase: phase.into(),
                    line: task.into(),
                    is_done,
                    about: String::new(),
                });
            } else if let (true, Some(task)) = (line.starts_with([' ', '\t']), tasks.last_mut()) {
                // Each line stays one, because the files and the check have lines of their own.
                task.about.push_str(line.trim());
                task.about.push_str("  \n");
            }
        }
        tasks
    }
}

/// The text of `tasks.md` with the box of this task changed, and nothing else. `None` when the task is not there any more.
pub fn ticked(text: &str, task: &Task) -> Option<String> {
    let is_it = |line: &str| box_of(line.trim_end()) == Some((task.is_done, task.line.trim_end()));
    let mut lines: Vec<_> = text.split_inclusive('\n').map(str::to_owned).collect();
    let line = lines.iter_mut().find(|line| is_it(line))?;
    let ticked = if task.is_done { "- [ ]" } else { "- [x]" };
    line.replace_range(..ticked.len(), ticked);
    Some(lines.concat())
}

/// Whether the box is ticked, and what follows it.
fn box_of(line: &str) -> Option<(bool, &str)> {
    let open = line.strip_prefix("- [ ] ").map(|task| (false, task));
    let done = line.strip_prefix("- [x] ").or(line.strip_prefix("- [X] "));
    open.or(done.map(|task| (true, task)))
}
