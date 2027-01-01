//! Rates commands for the user's decision.

use super::known_programs::{
    BUILDS, CORRECTS, FIND_ACTS, GIT_HARMS, GIT_LOOKS, GIT_LOOKS_WITH, GIT_REMOVES, HARMS, LOOKS,
    TESTS,
};
use crate::protocol::{Command, Grant, Risk};

/// How much harm a command could do. What we do not know is `Elevated`.
///
/// It looks at what the program is told to do and not at every word: searching for "deploy" is only a search.
pub fn rate(command: &Command) -> Risk {
    if only_looks(command) || builds_or_tests(command) {
        Risk::Normal
    } else if !corrects(command) && can_harm(command) {
        Risk::Destructive
    } else {
        Risk::Elevated
    }
}

/// What "allow for session" covers for a command: every use of the program that only looks, or else only this exact
/// command.
pub fn offered_grant(command: &Command) -> Grant {
    if only_looks(command) {
        Grant::Program(command.program.clone())
    } else {
        Grant::ExactCommand {
            program: command.program.clone(),
            arguments: command.arguments.clone(),
            folder: command.folder.clone(),
        }
    }
}

/// The name of the program, without its folder and `.exe`.
pub(super) fn program_name(command: &Command) -> String {
    let file = command.program.rsplit(['/', '\\']).next();
    let name = file.unwrap_or_default().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).into()
}

/// Takes the program as it was written, because `./ls` can be anything.
fn only_looks(command: &Command) -> bool {
    let has = |words: &[&str]| {
        command
            .arguments
            .iter()
            .any(|arg| words.contains(&arg.as_str()))
    };
    match command.program.as_str() {
        "git" => {
            let with = |form: &[&str; 2]| command.arguments.iter().take(2).eq(form);
            GIT_LOOKS.contains(&told_to(command)) || GIT_LOOKS_WITH.iter().any(with)
        }
        "find" => !has(FIND_ACTS),
        program => LOOKS.contains(&program),
    }
}

fn builds_or_tests(command: &Command) -> bool {
    let program = program_name(command);
    let python_module = match command.arguments.as_slice() {
        [flag, module, ..] if program.starts_with("python") && flag == "-m" => module,
        _ => "",
    };
    let builds =
        |(name, told): &(&str, &[&str])| *name == program && told.contains(&told_to(command));
    TESTS.contains(&program.as_str()) || TESTS.contains(&python_module) || BUILDS.iter().any(builds)
}

fn corrects(command: &Command) -> bool {
    let (program, told) = (program_name(command), told_to(command));
    CORRECTS.contains(&(program.as_str(), told))
}

fn can_harm(command: &Command) -> bool {
    let removes = |arg: &String| GIT_REMOVES.contains(&arg.as_str());
    let git_harms = program_name(command) == "git"
        && (GIT_HARMS.contains(&told_to(command)) || command.arguments.iter().any(removes));
    let mut words = std::iter::once(&command.program)
        .chain(&command.arguments)
        .flat_map(|text| text.split_whitespace());
    git_harms || words.any(names_harm)
}

/// Whether a word names something harmful. A path counts by its file name: `deploy/test.py` is a test, and
/// `scripts/deploy.sh` still deploys.
fn names_harm(word: &str) -> bool {
    let is_path = !word.contains("://");
    let named = if is_path {
        word.rsplit('/').next().unwrap_or(word)
    } else {
        word
    };
    named
        .split(|letter: char| !letter.is_alphanumeric() && letter != '_')
        .any(|part| HARMS.contains(&part.to_lowercase().as_str()))
}

/// The first argument that is not an option, such as `status` in `git status`.
fn told_to(command: &Command) -> &str {
    let mut arguments = command.arguments.iter();
    arguments
        .find(|arg| !arg.starts_with('-'))
        .map_or("", String::as_str)
}
