//! What `git log` prints when nobody asked for another form.

/// Up to this many commits are shown whole, because then their messages are what somebody wants to read.
const FEW: usize = 10;

/// One commit, read line by line.
#[derive(Default)]
struct Commit<'a> {
    name: &'a str,
    author: &'a str,
    date: &'a str,
    /// The lines of the message that are not empty.
    message: Vec<&'a str>,
}

/// One line for each of many commits. The output as it is when it has another form or few commits.
pub(super) fn shorten(output: &str) -> String {
    match commits(output) {
        Some(commits) if commits.len() > FEW => {
            let lines: Vec<_> = commits.iter().map(Commit::in_one_line).collect();
            lines.join("\n")
        }
        _ => output.into(),
    }
}

/// `None` when there is a line that this does not know.
fn commits(output: &str) -> Option<Vec<Commit<'_>>> {
    let mut commits: Vec<Commit<'_>> = Vec::new();
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        if let Some(name) = line.strip_prefix("commit ") {
            commits.push(Commit {
                name,
                ..Commit::default()
            });
            continue;
        }
        let commit = commits.last_mut()?;
        if let Some(text) = line.strip_prefix("    ") {
            commit.message.push(text);
        } else if let Some(author) = line.strip_prefix("Author: ") {
            commit.author = author;
        } else if let Some(date) = line.strip_prefix("Date: ") {
            commit.date = date.trim();
        } else if !line.starts_with("Merge: ") {
            return None;
        }
    }
    Some(commits)
}

impl Commit<'_> {
    /// `1f2e3d4 (main) Oct 30 2026 Ada: Correct the sum [2 more lines]`
    fn in_one_line(&self) -> String {
        let (hash, branches) = self.name.split_once(' ').unwrap_or((self.name, ""));
        let hash = hash.get(..7).unwrap_or(hash);
        let author = self.author.split(" <").next().unwrap_or_default();
        let subject = self.message.first().copied().unwrap_or_default();
        let mut line = [hash, branches, &day(self.date), author]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        line += &format!(": {subject}");
        if self.message.len() > 1 {
            line += &format!(" [{} more lines]", self.message.len() - 1);
        }
        line
    }
}

/// The day of `Fri Oct 30 17:31:56 2026 +0200` or `2026-10-30 17:31:56 +0200`.
fn day(date: &str) -> String {
    let words: Vec<_> = date.split_whitespace().collect();
    match words[..] {
        [_, month, day, _, year, _] => format!("{month} {day} {year}"),
        [day, ..] => day.into(),
        [] => String::new(),
    }
}
