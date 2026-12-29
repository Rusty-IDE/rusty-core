//! Values that become known only during a run, such as `{version}`.

use std::collections::BTreeMap;

use crate::protocol::{Command, CommandLimits, OpenWorkflow, Proof};

/// The longest value, in characters.
const LONGEST: usize = 200;

/// The names in a text, each of which stands for a value.
pub(super) fn names_in(text: &str) -> impl Iterator<Item = &str> {
    let begun = text.split('{').skip(1);
    let names = begun.filter_map(|rest| Some(rest.split_once('}')?.0));
    names.filter(|name| is_name(name))
}

fn is_name(name: &str) -> bool {
    let fits =
        |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_';
    name.starts_with(|first: char| first.is_ascii_lowercase()) && name.chars().all(fits)
}

/// The names in a proof that have no value yet.
pub(super) fn missing_in<'a>(
    proof: &'a Proof,
    values: &'a BTreeMap<String, String>,
) -> impl Iterator<Item = &'a str> {
    let names = proof.arguments.iter().flat_map(|word| names_in(word));
    names.filter(|name| !values.contains_key(*name))
}

/// Puts the values in. A name without one stays as it is.
pub(super) fn filled(text: &str, values: &BTreeMap<String, String>) -> String {
    values.iter().fold(text.to_owned(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

/// The commands that prove the current step with the values it brings, or what is wrong with the values.
///
/// A value of an earlier step stays as it is, because its proofs passed and the user agreed with that one.
pub(crate) fn commands_of(
    open: &OpenWorkflow,
    values: &BTreeMap<String, String>,
    limits: CommandLimits,
) -> Result<Vec<Command>, String> {
    let mut all = open.values();
    for (name, value) in values {
        if let Some(problem) = problem_with(name, value) {
            return Err(problem);
        }
        let known = all.insert(name.clone(), value.clone());
        if let Some(known) = known.filter(|known| known != value) {
            return Err(format!(
                "\"{name}\" is \"{known}\" since an earlier step and cannot change any more."
            ));
        }
    }
    let proofs = open.current().into_iter().flat_map(|step| &step.proofs);
    let commands = proofs.map(|proof| command_of(proof, &all, limits));
    commands.collect::<Result<_, _>>().map_err(|missing| {
        format!(
            "The commands that prove this step need these values: {}. Send them with the step.",
            missing.join(", ")
        )
    })
}

/// The command of a proof, or the names that still need a value.
///
/// The values go into words that were split before, so none of them can add an argument.
pub(super) fn command_of(
    proof: &Proof,
    values: &BTreeMap<String, String>,
    limits: CommandLimits,
) -> Result<Command, Vec<String>> {
    let missing: Vec<_> = missing_in(proof, values).map(Into::into).collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let arguments = proof.arguments.iter();
    Ok(Command {
        program: proof.program.clone(),
        arguments: arguments.map(|word| filled(word, values)).collect(),
        folder: proof.folder.clone(),
        limits: Some(limits),
    })
}

/// Why this cannot be a value. One that begins with `-` would be an option: `--help` makes almost every command pass.
pub(super) fn problem_with(name: &str, value: &str) -> Option<String> {
    let problem = if !is_name(name) {
        "its name can only have small letters, digits and _"
    } else if value.trim().is_empty() {
        "it is empty"
    } else if value.starts_with('-') {
        "it begins with \"-\", so a command would take it for an option"
    } else if value.contains(['{', '}', '\n']) || value.chars().count() > LONGEST {
        "it has to be one short line without { and }"
    } else {
        return None;
    };
    Some(format!("The value \"{name}\" cannot be used: {problem}."))
}
