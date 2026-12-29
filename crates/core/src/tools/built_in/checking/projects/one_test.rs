//! Narrows a test check to one file or name.

use super::{place::fits, project::Check, technology::OneTest};
use crate::protocol::WorkspacePath;

/// The tests to run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WantedTest {
    /// Those in this file.
    pub file: Option<WorkspacePath>,
    /// Those with this name.
    pub name: Option<String>,
}

/// The checks that run only the wanted tests. Those that cannot run them are left out. Fails with a text for the model
/// when none is left.
pub fn only_test(checks: &[Check], wanted: &WantedTest) -> Result<Vec<Check>, String> {
    if wanted
        .name
        .as_ref()
        .is_some_and(|name| name.trim().is_empty() || name.starts_with('-'))
    {
        return Err(
            "test_name must be the name of a test. It cannot be empty or start with a dash.".into(),
        );
    }
    let mut narrowed = Vec::new();
    let mut problems = Vec::new();
    for check in checks {
        match only(check, wanted) {
            Ok(check) => narrowed.push(check),
            Err(problem) => problems.push(format!("{}: {problem}", check.line())),
        }
    }
    if narrowed.is_empty() {
        return Err(format!(
            "These tests cannot be chosen.\n- {}\nRun the whole check, or use run_command.",
            problems.join("\n- ")
        ));
    }
    Ok(narrowed)
}

fn only(check: &Check, wanted: &WantedTest) -> Result<Check, String> {
    let unknown = "it is not known how it runs one test. save_checks can teach it";
    let how = check.one_test.as_ref().ok_or(unknown)?;
    if let Some(file) = &wanted.file {
        check_file(how, check, file)?;
    }
    if wanted.name.is_some() && how.name.is_empty() {
        return Err("it cannot choose a test by its name. Give test_file".into());
    }
    let added = match (&wanted.file, &wanted.name) {
        (Some(_), Some(_)) if !how.both.is_empty() => how.both.clone(),
        (file, name) => {
            let file = file.iter().flat_map(|_| how.file.clone());
            file.chain(name.iter().flat_map(|_| how.name.clone()))
                .collect()
        }
    };
    let mut check = check.clone();
    // These give arguments to the program of a script only after `--`.
    if ["npm", "composer"].contains(&check.words[0].as_str())
        && check.words.get(1).is_some_and(|word| word == "run")
    {
        check.words.push("--".into());
    }
    let added = added.iter().map(|word| filled(word, &check.folder, wanted));
    let added: Vec<_> = added.collect();
    check.words.extend(added);
    if let Some(file) = wanted.file.as_ref().filter(|_| how.in_its_folder) {
        check.folder = file.folder();
    }
    Ok(check)
}

fn check_file(how: &OneTest, check: &Check, file: &WorkspacePath) -> Result<(), String> {
    if file.below(&check.folder).is_none() {
        return Err(format!(
            "{} is not in {}",
            file.as_str(),
            check.folder.as_str()
        ));
    }
    if !how.files.is_empty() && !fits(&how.files, file) {
        return Err(format!(
            "it only runs files like {}. Give test_name for others",
            how.files.join(", ")
        ));
    }
    if how.file.is_empty() && !how.in_its_folder {
        return Err("it cannot run one file. Give test_name".into());
    }
    Ok(())
}

/// Puts the wanted test into a word of the description.
fn filled(word: &str, folder: &WorkspacePath, wanted: &WantedTest) -> String {
    let file = wanted.file.as_ref();
    let below = file.and_then(|file| file.below(folder)).unwrap_or_default();
    let file_name = file.map(WorkspacePath::file_name).unwrap_or_default();
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    let name = wanted.name.as_deref().unwrap_or_default();
    // The name comes last, so that nothing in it is replaced.
    word.replace("{file}", below)
        .replace("{stem}", stem)
        .replace("{pattern}", &regex::escape(name))
        .replace("{name}", name)
}
