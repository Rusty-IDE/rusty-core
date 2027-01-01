//! Finds the folder of a library.

use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, sync::LazyLock};

use regex::Regex;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use super::{
    archives::Archives,
    patterns::{expand, filled, words_of, Around, Words},
};
use crate::{
    protocol::WorkspacePath,
    tools::files::{file_source::FileSource, walk::Selection, DiskFiles, FileError},
};

/// How deep projects are looked for.
const LEVELS: usize = 5;

/// The largest lock file that is read, in bytes.
const LARGEST: u64 = 10 * 1024 * 1024;

/// The most parts of a path that can belong to the name, as in `github.com/aws/aws-sdk-go-v2/service/s3`.
const LONGEST_NAME: usize = 6;

#[expect(
    clippy::expect_used,
    reason = "the file is ours, and the tests read it"
)]
static PLACES: LazyLock<Vec<Kind>> = LazyLock::new(|| {
    let places: Places =
        toml::from_str(include_str!("places.toml")).expect("our places are correct");
    places.kind
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Places {
    kind: Vec<Kind>,
}

/// A kind of project. `places.toml` explains the fields.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Kind {
    name: String,
    found_by: Vec<String>,
    #[serde(default)]
    locked: Vec<String>,
    places: Vec<String>,
    missing: String,
}

/// The folders of the projects of one kind, each with what the files say that show it.
type Projects = BTreeMap<PathBuf, String>;

/// Finds the libraries of a project.
pub struct Libraries {
    project: DiskFiles,
    around: Around,
    archives: Archives,
}

/// A library, and where in it a path leads.
pub struct Found {
    /// What its paths begin with, as it was asked for.
    pub name: String,
    pub files: DiskFiles,
    pub inside: WorkspacePath,
}

/// A name that may be one of a library, with a version when one was asked for.
struct Wanted<'a> {
    words: Words,
    version: Option<&'a str>,
}

impl Libraries {
    /// Those of this project. `home` is the home folder of the user, where most are kept, and `variable` reads a variable of the
    /// system, which can name another place.
    pub fn new(project: DiskFiles, home: PathBuf, variable: fn(&str) -> Option<OsString>) -> Self {
        Self {
            around: Around {
                workspace: project.folder().into(),
                home,
                variable,
            },
            project,
            archives: Archives::default(),
        }
    }

    /// Follows a path such as `serde/src/lib.rs` or `@types/node@22.1.0/fs.d.ts`. It waits for the disk.
    ///
    /// The name can have several parts, so the longest that is a library counts.
    pub(super) fn find(&self, path: &str, cancel: &CancellationToken) -> Result<Found, FileError> {
        let parts: Vec<_> = path.split('/').collect();
        let allowed = |letter: char| letter.is_alphanumeric() || "@._:+-~/".contains(letter);
        if path.is_empty() || !path.chars().all(allowed) {
            return Err(problem(
                "Name the library, such as library:serde/src/lib.rs.",
            ));
        }
        let kinds = self.kinds(cancel)?;
        for count in (1..=parts.len().min(LONGEST_NAME)).rev() {
            let name = parts[..count].join("/");
            for (kind, projects) in &kinds {
                if let Some(folder) = self.folder(kind, projects, &name)? {
                    return Ok(Found {
                        name,
                        files: DiskFiles::of_library(&folder)?,
                        inside: WorkspacePath::new(parts[count..].join("/"))
                            .map_err(|error| problem(&error.to_string()))?,
                    });
                }
            }
        }
        Err(missing(path, &kinds))
    }

    /// The kinds of projects that are here, each with its folders and what the files in them say.
    fn kinds(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Vec<(&'static Kind, Projects)>, FileError> {
        let root = WorkspacePath::default();
        let found_by: Vec<_> = PLACES
            .iter()
            .flat_map(|kind| kind.found_by.clone())
            .collect();
        let selection = Selection::new(&root, Some(LEVELS), &found_by)?;
        let entries = self.project.entries(&selection, cancel)?;
        let mut kinds = Vec::new();
        for kind in PLACES.iter() {
            let of_kind = Selection::new(&root, None, &kind.found_by)?;
            let mut projects = Projects::new();
            for entry in entries.iter().filter(|entry| of_kind.takes(entry)) {
                let folder = self.project.folder().join(entry.path.folder().as_str());
                let text = self.project.text(&entry.path, LARGEST);
                *projects.entry(folder).or_default() += &text.unwrap_or_default();
            }
            if !projects.is_empty() {
                kinds.push((kind, projects));
            }
        }
        Ok(kinds)
    }

    /// The folder of a library with exactly this name. Fails when there are several versions and none was asked for.
    fn folder(
        &self,
        kind: &Kind,
        projects: &Projects,
        name: &str,
    ) -> Result<Option<PathBuf>, FileError> {
        let wanted = Wanted::new(name);
        for place in &kind.places {
            let mut versions = BTreeMap::new();
            for (project, text) in projects {
                for words in wanted.each_version(kind, text) {
                    for (path, version) in expand(place, &words, project, &self.around) {
                        versions.entry(version).or_insert(path);
                    }
                }
            }
            if versions.len() > 1 {
                let names = versions.keys().flatten();
                let names: Vec<_> = names
                    .map(|version| format!("library:{name}@{version}"))
                    .collect();
                let text = format!(
                    "There are several versions. Use one of {}.",
                    names.join(", ")
                );
                return Err(problem(&text));
            }
            if let Some(path) = versions.into_values().next() {
                return self.opened(path);
            }
        }
        Ok(None)
    }

    /// A file that is no archive is no library.
    fn opened(&self, path: PathBuf) -> Result<Option<PathBuf>, FileError> {
        if path.is_dir() {
            return Ok(Some(path));
        }
        if path.extension().is_none_or(|ending| ending != "jar") {
            return Ok(None);
        }
        let folder = self.archives.folder(&path);
        folder
            .map(Some)
            .map_err(|error| FileError::Unavailable(error.to_string()))
    }
}

impl<'a> Wanted<'a> {
    fn new(name: &'a str) -> Self {
        // The name can begin with `@` itself.
        let (name, version) = match name.rsplit_once('@') {
            Some((name, version))
                if !name.is_empty() && !name.ends_with('/') && !version.contains('/') =>
            {
                (name, Some(version))
            }
            _ => (name, None),
        };
        Self {
            words: words_of(name),
            version,
        }
    }

    /// The words for each version that counts: the one that was asked for, those the project names, or else any.
    fn each_version(&self, kind: &Kind, text: &str) -> Vec<Words> {
        if let Some(version) = self.version {
            return vec![self.with([("version", version)])];
        }
        let mut all = Vec::new();
        for locked in &kind.locked {
            let pattern = filled(locked, &self.words, regex::escape);
            let Ok(pattern) = Regex::new(&pattern) else {
                continue;
            };
            for found in pattern.captures_iter(text) {
                let groups = pattern.capture_names().flatten();
                all.push(
                    self.with(groups.filter_map(|name| Some((name, found.name(name)?.as_str())))),
                );
            }
        }
        if all.is_empty() {
            all.push(self.words.clone());
        }
        all
    }

    fn with<'b>(&self, more: impl IntoIterator<Item = (&'b str, &'b str)>) -> Words {
        let more = more.into_iter();
        let more = more.map(|(word, value)| (word.to_owned(), value.to_owned()));
        self.words.clone().into_iter().chain(more).collect()
    }
}

fn missing(path: &str, kinds: &[(&Kind, Projects)]) -> FileError {
    if kinds.is_empty() {
        return problem("No project was found here whose libraries can be read.");
    }
    let hints = kinds
        .iter()
        .map(|(kind, _)| format!("- {}: {}", kind.name, kind.missing));
    let hints: Vec<_> = hints.collect();
    problem(&format!(
        "There is no library for library:{path} on this computer, or it has another name. Look at what the project depends on.\n{}",
        hints.join("\n")
    ))
}

fn problem(text: &str) -> FileError {
    FileError::Library(text.into())
}
