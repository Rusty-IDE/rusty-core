//! Finds folders whose names fit a pattern of `places.toml`.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::read_dir,
    path::{Path, PathBuf},
};

use regex::Regex;

/// What stands for a version nobody knows. It begins with a number, so that `tokio` does not find `tokio-util`.
const ANY_VERSION: &str = r"(?P<version>v?[0-9][^/]*)";

/// Where places are looked for.
pub struct Around {
    /// The folder that is open in the app.
    pub workspace: PathBuf,
    /// The home folder of the user.
    pub home: PathBuf,
    /// Reads a variable of the system.
    pub variable: fn(&str) -> Option<OsString>,
}

/// Values for the words in braces.
pub type Words = BTreeMap<String, String>;

/// The words that a name gives. Those of Java only when it has both parts.
pub fn words_of(name: &str) -> Words {
    let go: String = name
        .chars()
        .flat_map(|letter| {
            let mark = letter.is_ascii_uppercase().then_some('!');
            mark.into_iter().chain([letter.to_ascii_lowercase()])
        })
        .collect();
    let mut words = vec![
        ("name", name.to_owned()),
        ("lower", name.to_lowercase()),
        ("python", name.replace('-', "_")),
        ("go", go),
    ];
    if let Some((group, artifact)) = name.split_once(':') {
        words.push(("group", group.into()));
        words.push(("group_path", group.replace('.', "/")));
        words.push(("artifact", artifact.into()));
    }
    let owned = |(word, value): (&str, String)| (word.to_owned(), value);
    words.into_iter().map(owned).collect()
}

/// The text with these words filled in. Each value passes through `write` first.
pub fn filled(text: &str, words: &Words, write: impl Fn(&str) -> String) -> String {
    let fill = |text: String, (word, value): (&String, &String)| {
        text.replace(&format!("{{{word}}}"), &write(value))
    };
    words.iter().fold(text.into(), fill)
}

/// What fits a place, with its version when the place names one that `words` does not know. Empty when the place has a word that
/// nobody knows, or a variable that is not set.
///
/// What lies in the project must stay in the workspace. Otherwise a link in a project from the web could lead to any file.
pub fn expand(
    place: &str,
    words: &Words,
    project: &Path,
    around: &Around,
) -> Vec<(PathBuf, Option<String>)> {
    let place = filled(place, words, str::to_owned);
    let (folder, rest) = place.split_once('/').unwrap_or(("", &place));
    let (start, rest) = match folder {
        "" => (PathBuf::from("/"), rest),
        "~" => (around.home.clone(), rest),
        name if name.starts_with('$') => match (around.variable)(&name[1..]) {
            Some(folder) => (folder.into(), rest),
            None => return Vec::new(),
        },
        _ => (project.into(), place.as_str()),
    };
    let start_is_project = start == project;
    let known = words.get("version").cloned();
    let mut found = vec![(start, known)];
    for name in rest.split('/') {
        found = found
            .iter()
            .flat_map(|(folder, version)| step(folder, name, version.as_ref()))
            .collect();
    }
    if start_is_project {
        let stays = |path: &Path| {
            path.canonicalize()
                .is_ok_and(|real| real.starts_with(&around.workspace))
        };
        found.retain(|(path, _)| stays(path));
    }
    found
}

/// What fits this name in a folder.
fn step(folder: &Path, name: &str, version: Option<&String>) -> Vec<(PathBuf, Option<String>)> {
    if !name.contains(['*', '{']) {
        let path = folder.join(name);
        let found = path.exists().then(|| (path, version.cloned()));
        return found.into_iter().collect();
    }
    // The same version can be in a place twice.
    let name = version.map_or_else(|| name.into(), |known| name.replace("{version}", known));
    let pattern = regex::escape(&name)
        .replace(r"\*", "[^/]*")
        .replace(r"\{version\}", ANY_VERSION);
    let Ok(pattern) = Regex::new(&format!("^{pattern}$")) else {
        return Vec::new();
    };
    let entries = read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let groups = pattern.captures(&name)?;
            let here = groups
                .name("version")
                .map(|version| version.as_str().into());
            Some((entry.path(), here.or_else(|| version.cloned())))
        })
        .collect();
    found.sort();
    found
}
