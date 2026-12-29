//! What `git` prints when it shows changes: `git diff`, `git show` and `git log -p`.

use std::borrow::Cow;

/// How many changed lines of one place are shown. A new file is one place.
const CHANGED_LINES: usize = 150;

/// Files that a program writes. Nobody reads their changes line by line.
const GENERATED: &[&str] = &[
    "Cargo.lock",
    "bun.lock",
    "composer.lock",
    "go.sum",
    "package-lock.json",
    "pnpm-lock.yaml",
    "poetry.lock",
    "uv.lock",
    "yarn.lock",
];

/// Shows how much changed in generated files instead of what, and cuts very long changes. Every change keeps its place.
///
/// Output without changes, such as `git status`, stays as it is.
pub(super) fn shorten(output: &str) -> String {
    let mut diff = Diff::default();
    for line in output.lines() {
        diff.add(line);
    }
    diff.end_place();
    diff.kept.join("\n")
}

/// The changes, read line by line.
#[derive(Default)]
struct Diff<'a> {
    kept: Vec<Cow<'a, str>>,
    part: Part,
    /// Changed lines since the last place, those left out included.
    changed: usize,
}

/// Which part of the output is read.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Text around the changes, such as the message of a commit.
    #[default]
    Text,
    /// The lines that name a file.
    FileName,
    /// The changes of a file that a person writes.
    Changes,
    /// The changes of a generated file.
    Generated,
}

impl<'a> Diff<'a> {
    fn add(&mut self, line: &'a str) {
        if line.starts_with("commit ") {
            self.end_place();
            self.part = Part::Text;
        }
        if line.starts_with("diff --git ") {
            self.end_place();
            let name = line.rsplit('/').next().unwrap_or_default();
            self.part = if GENERATED.contains(&name) {
                Part::Generated
            } else {
                Part::FileName
            };
            self.kept.push(line.into());
            return;
        }
        match self.part {
            Part::Text => self.kept.push(line.into()),
            Part::FileName if line.starts_with("@@") => self.start_place(line),
            Part::FileName => self.add_name(line),
            Part::Changes if line.starts_with("@@") => self.start_place(line),
            Part::Changes => self.add_change(line),
            Part::Generated => self.count(line),
        }
    }

    fn start_place(&mut self, line: &'a str) {
        self.end_place();
        self.part = Part::Changes;
        self.kept.push(line.into());
    }

    /// The line before already names the file.
    fn add_name(&mut self, line: &'a str) {
        let known = ["index ", "--- ", "+++ "];
        if !known.iter().any(|start| line.starts_with(start)) {
            self.kept.push(line.into());
        }
    }

    fn add_change(&mut self, line: &'a str) {
        self.count(line);
        if self.changed <= CHANGED_LINES {
            self.kept.push(line.into());
        }
    }

    fn count(&mut self, line: &str) {
        let names_file =
            self.part == Part::Generated && (line.starts_with("--- ") || line.starts_with("+++ "));
        if line.starts_with(['+', '-']) && !names_file {
            self.changed += 1;
        }
    }

    /// Says how much was left out since the last place.
    fn end_place(&mut self) {
        let left_out = match self.part {
            Part::Generated => self.changed,
            Part::Changes => self.changed.saturating_sub(CHANGED_LINES),
            Part::Text | Part::FileName => 0,
        };
        if left_out > 0 {
            let note = format!("[{left_out} changed lines left out]");
            self.kept.push(note.into());
        }
        self.changed = 0;
    }
}
