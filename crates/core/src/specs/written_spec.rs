//! Looks for mistakes in a spec.

use std::collections::BTreeMap;

use super::{
    capability::names_in,
    numbers,
    spec::{Becomes, How, Requirement, Spec},
    Found,
};

const HEADINGS: [&str; 6] = [
    "Why",
    "What changes",
    "Requirements",
    "Out of scope",
    "Assumptions",
    "Open questions",
];

/// Nobody can check these.
const VAGUE: [&str; 12] = [
    "appropriate",
    "appropriately",
    "correctly",
    "easily",
    "easy",
    "fast",
    "intuitive",
    "properly",
    "quickly",
    "reasonable",
    "seamless",
    "user-friendly",
];

/// `capabilities` has the text of each capability that the spec names and that exists.
pub(crate) fn spec_problems(spec: &Spec, capabilities: &BTreeMap<String, String>) -> Found {
    let mut found = Found::default();
    found.mistakes.extend(form(spec));
    for requirement in &spec.requirements {
        found.mistakes.extend(requirement_problems(requirement));
        let becomes = requirement.becomes.iter().flatten();
        let wrong = becomes.filter_map(|one| becomes_problem(one, capabilities));
        found.mistakes.extend(wrong);
        found.hints.extend(vague(requirement));
    }
    let open = spec.open_questions.trim();
    if !open.is_empty() && !open.to_lowercase().starts_with("none") {
        let hint = "There are open questions. Ask the user, or decide them and write that below Assumptions.";
        found.hints.push(hint.into());
    }
    found
}

fn form(spec: &Spec) -> Vec<String> {
    let mut mistakes = Vec::new();
    if spec.title.is_empty() {
        mistakes.push("It has no title, such as \"# Photo albums\".".into());
    }
    let has = |heading: &&str| {
        let mut all = spec.headings.iter();
        all.any(|one| one.eq_ignore_ascii_case(heading))
    };
    let missing = HEADINGS.iter().filter(|heading| !has(heading));
    mistakes.extend(missing.map(|heading| format!("The heading \"## {heading}\" is missing.")));
    if spec.requirements.is_empty() {
        mistakes.push("It has no requirement, such as \"### R1: Albums have a name\".".into());
    }
    let requirements = spec.requirements.iter();
    let requirements: Vec<_> = requirements.filter_map(|one| one.number).collect();
    mistakes.extend(numbers::problems('R', &requirements));
    mistakes.extend(numbers::problems('C', &spec.criteria()));
    mistakes
}

fn requirement_problems(requirement: &Requirement) -> Vec<String> {
    let name = name_of(requirement);
    let mut mistakes = Vec::new();
    if requirement.number.is_none() {
        mistakes.push(format!("{name} has no number, such as \"### R1: Title\"."));
    }
    if requirement.text.trim().is_empty() {
        mistakes.push(format!(
            "{name} does not say in a sentence what is so afterwards."
        ));
    }
    if requirement.criteria.is_empty() {
        mistakes.push(format!(
            "{name} has no criterion, such as \"- C1: WHEN … THEN …\"."
        ));
    }
    if requirement.becomes.is_empty() {
        mistakes.push(format!("{name} has no line \"Capability:\"."));
    }
    let unread = requirement
        .becomes
        .iter()
        .filter_map(|one| one.as_ref().err());
    mistakes.extend(unread.map(|line| {
        format!("{name}: \"{line}\" has another form than: Capability: photo-albums (adds \"Album names\"). The name has small letters, digits and -.")
    }));
    for criterion in &requirement.criteria {
        let text = &criterion.text;
        let Some(number) = criterion.number else {
            mistakes.push(format!("{name}: \"{text}\" has no number, such as C1."));
            continue;
        };
        if !(text.contains("WHEN ") && text.contains("THEN ")) {
            mistakes.push(format!("C{number} has no WHEN and THEN."));
        }
    }
    mistakes
}

fn becomes_problem(one: &Becomes, capabilities: &BTreeMap<String, String>) -> Option<String> {
    let Becomes {
        capability,
        how,
        name,
    } = one;
    let text = capabilities.get(capability).map_or("", String::as_str);
    let is_there = names_in(text).any(|known| known == name);
    match how {
        How::Adds if is_there => Some(format!(
            "The capability {capability} has \"{name}\" already. Say that it changes, or give the new one another name."
        )),
        How::Changes | How::Removes if !is_there => {
            let known: Vec<_> = names_in(text).collect();
            let known = match known.join("\", \"") {
                none if none.is_empty() => "It has none".into(),
                known => format!("It has \"{known}\""),
            };
            Some(format!("The capability {capability} has no requirement \"{name}\". {known}."))
        }
        How::Adds | How::Changes | How::Removes => None,
    }
}

fn vague(requirement: &Requirement) -> Vec<String> {
    let hints = requirement.criteria.iter().filter_map(|criterion| {
        let text = criterion.text.to_lowercase();
        let mut words = text.split(|sign: char| !sign.is_alphanumeric() && sign != '-');
        let word = words.find(|word| VAGUE.contains(word))?;
        let number = criterion.number?;
        Some(format!("C{number} says \"{word}\". Say what can be seen."))
    });
    hints.collect()
}

fn name_of(requirement: &Requirement) -> String {
    match requirement.number {
        Some(number) => format!("R{number}"),
        None => format!("The requirement \"{}\"", requirement.title),
    }
}
