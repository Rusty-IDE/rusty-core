//! What a change would destroy.

use std::{collections::BTreeSet, path::Path};

use crate::{
    protocol::{FileRisk, WhyRisky, WorkspacePath},
    tools::FileChange,
};

/// A shorter file is quickly written again.
const FEWEST_LINES: usize = 20;

/// How many lost lines the user sees.
const SHOWN: usize = 20;

/// Files that end like this show how to write a file with secrets, and hold none.
const EXAMPLES: [&str; 3] = ["example", "sample", "template"];

const KEY_FILES: [&str; 6] = ["pem", "key", "p12", "pfx", "jks", "keystore"];

/// A change of a file that exists, with the text it has now.
pub(super) struct Replaced<'a> {
    pub change: &'a FileChange,
    pub before: String,
}

/// The files that need the user's agreement. `changes` is everything that is written together, because a line that
/// moves to another file is not lost.
pub(super) fn risks(replaced: &[Replaced<'_>], changes: &[FileChange]) -> Vec<FileRisk> {
    let kept: BTreeSet<_> = changes.iter().map(new_text).flat_map(lines).collect();
    let risk = |file: &Replaced<'_>| {
        let path = file.change.path().clone();
        let why = if holds_secrets(&path) {
            WhyRisky::HoldsSecrets
        } else {
            most_is_lost(&file.before, new_text(file.change), &kept)?
        };
        Some(FileRisk { path, why })
    };
    replaced.iter().filter_map(risk).collect()
}

/// Whether at least half of the lines are gone and the file is at least a quarter shorter. A file that keeps its length
/// was rewritten, and not cut.
fn most_is_lost(before: &str, now: &str, kept: &BTreeSet<&str>) -> Option<WhyRisky> {
    let of = lines(before).count();
    let lost: Vec<_> = lines(before).filter(|line| !kept.contains(line)).collect();
    let is_cut = lines(now).count() * 4 <= of * 3;
    if of < FEWEST_LINES || lost.len() * 2 < of || !is_cut {
        return None;
    }
    Some(WhyRisky::MostIsLost {
        lost: lost.len(),
        of,
        first: lost.into_iter().take(SHOWN).map(String::from).collect(),
    })
}

fn holds_secrets(path: &WorkspacePath) -> bool {
    let name = path.file_name().to_lowercase();
    let end = Path::new(&name).extension().unwrap_or_default();
    let ends_with = |ends: &[&str]| ends.iter().any(|one| end == *one);
    let is_settings = name == ".env" || name.starts_with(".env.");
    (is_settings && !ends_with(&EXAMPLES)) || ends_with(&KEY_FILES) || name.starts_with("id_rsa")
}

fn new_text(change: &FileChange) -> &str {
    match change {
        FileChange::Write { text, .. } => text,
        FileChange::Delete { .. } => "",
    }
}

/// The lines that hold something, without the spaces around them, so that moving code to the right loses nothing.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty())
}
