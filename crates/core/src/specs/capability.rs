//! Changes what a project can do now, `capabilities/NAME/spec.md`.

use chrono::NaiveDate;

use super::spec::{Becomes, How, Requirement};

/// Older files have only the name behind the signs.
const HEADING: &str = "### ";
const WORD: &str = "Requirement: ";

/// Which change did it, and when.
pub(crate) struct Changed<'a> {
    pub by: &'a str,
    pub day: NaiveDate,
}

/// The names of the requirements in a capability.
pub(super) fn names_in(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(name_in)
}

fn name_in(line: &str) -> Option<&str> {
    let name = line.strip_prefix(HEADING)?;
    Some(name.strip_prefix(WORD).unwrap_or(name).trim())
}

/// The capability after a requirement was added, changed or removed there. The others stay as they are. The error is for the
/// model.
pub(crate) fn with_requirement(
    text: &str,
    requirement: &Requirement,
    becomes: &Becomes,
    changed: &Changed<'_>,
) -> Result<String, String> {
    let Becomes {
        capability,
        how,
        name,
    } = becomes;
    let place = place_of(text, name);
    let (before, after) = match (how, place) {
        (How::Adds, None) => (text, ""),
        (How::Changes | How::Removes, Some((start, end))) => (&text[..start], &text[end..]),
        (How::Adds, Some(_)) => {
            return Err(format!("{capability} has a requirement \"{name}\" already"))
        }
        (How::Changes | How::Removes, None) => {
            return Err(format!("{capability} has no requirement \"{name}\""))
        }
    };
    // New ones are written like those that are there.
    let is_old = names_in(text).next().is_some() && !text.contains("\n### Requirement: ");
    let word = if is_old { "" } else { WORD };
    let block = match how {
        How::Adds | How::Changes => {
            written(requirement, &format!("{HEADING}{word}{name}"), changed)
        }
        How::Removes => String::new(),
    };
    let parts = [before, &block, after].map(str::trim);
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    Ok(parts.collect::<Vec<_>>().join("\n\n") + "\n")
}

/// Where a requirement begins, and where the next heading of its level or above does.
fn place_of(text: &str, name: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let is_heading = ["# ", "## ", HEADING]
            .iter()
            .any(|one| line.starts_with(one));
        match start {
            Some(start) if is_heading => return Some((start, at)),
            None if name_in(line) == Some(name) => start = Some(at),
            Some(_) | None => {}
        }
        at += line.len();
    }
    start.map(|start| (start, at))
}

fn written(requirement: &Requirement, heading: &str, changed: &Changed<'_>) -> String {
    let criteria = requirement.criteria.iter();
    let criteria: Vec<_> = criteria.map(|one| format!("- {}", one.text)).collect();
    format!(
        "{heading}\n{}\n\n#### Scenarios\n{}\n\n_Changed by {} ({})._",
        requirement.text.trim(),
        criteria.join("\n"),
        changed.by,
        changed.day
    )
}
