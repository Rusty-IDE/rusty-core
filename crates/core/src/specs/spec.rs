//! Reads `spec.md`.

use std::collections::BTreeSet;

/// What a change must do.
#[derive(Debug, Default)]
pub(crate) struct Spec {
    pub title: String,
    /// The headings with two signs, such as `Why`.
    pub headings: Vec<String>,
    pub requirements: Vec<Requirement>,
    /// What stands below `Open questions`.
    pub open_questions: String,
}

/// Something that the project can do afterwards.
#[derive(Debug, Default)]
pub(crate) struct Requirement {
    /// `None` when its heading has none.
    pub number: Option<u32>,
    pub title: String,
    pub text: String,
    /// What becomes of it in the capabilities. A line that cannot be read is an error.
    pub becomes: Vec<Result<Becomes, String>>,
    pub criteria: Vec<Criterion>,
}

/// Something a person can see or a test can check.
#[derive(Debug)]
pub(crate) struct Criterion {
    /// `None` when it has none.
    pub number: Option<u32>,
    pub text: String,
}

/// `(adds "Album names")` of the capability `photo-albums`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Becomes {
    pub capability: String,
    pub how: How,
    /// The name of the requirement there.
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    Adds,
    Changes,
    Removes,
}

const CAPABILITY: &str = "Capability:";

impl Spec {
    pub fn read(text: &str) -> Self {
        let mut spec = Self::default();
        for line in text.lines() {
            let section = spec.headings.last().map(|heading| heading.to_lowercase());
            if let Some(title) = line.strip_prefix("# ") {
                spec.title = title.trim().into();
            } else if let Some(heading) = line.strip_prefix("## ") {
                spec.headings.push(heading.trim().into());
            } else if section.as_deref() == Some("requirements") {
                spec.add(line);
            } else if section.as_deref() == Some("open questions") {
                spec.open_questions.push_str(line);
                spec.open_questions.push('\n');
            }
        }
        spec
    }

    /// Adds a line below `Requirements`.
    fn add(&mut self, line: &str) {
        if let Some(heading) = line.strip_prefix("### ") {
            let (number, title) = numbered('R', heading);
            self.requirements.push(Requirement {
                number,
                title: title.into(),
                ..Requirement::default()
            });
        } else if let Some(requirement) = self.requirements.last_mut() {
            requirement.add(line);
        }
    }

    /// The names of the capabilities that it changes.
    pub fn capabilities(&self) -> BTreeSet<&str> {
        let becomes = self.requirements.iter().flat_map(|one| &one.becomes);
        let names = becomes.flatten().map(|one| one.capability.as_str());
        names.collect()
    }

    /// The numbers of all criteria, in the order of the file.
    pub fn criteria(&self) -> Vec<u32> {
        let criteria = self.requirements.iter().flat_map(|one| &one.criteria);
        criteria.filter_map(|criterion| criterion.number).collect()
    }
}

impl Requirement {
    fn add(&mut self, line: &str) {
        if let Some(becomes) = line.trim().strip_prefix(CAPABILITY) {
            self.becomes.extend(read_becomes(becomes.trim()));
            return;
        }
        let item = line.strip_prefix("- ").map(|item| numbered('C', item));
        if let Some((number, text)) = item {
            if number.is_some() || text.starts_with("WHEN ") {
                let text = text.into();
                self.criteria.push(Criterion { number, text });
                return;
            }
        }
        let goes_on = line.starts_with([' ', '\t']) && !line.trim().is_empty();
        match self.criteria.last_mut() {
            Some(criterion) if goes_on => {
                criterion.text.push('\n');
                criterion.text.push_str(line.trim_end());
            }
            Some(_) | None => {
                self.text.push_str(line.trim_end());
                self.text.push('\n');
            }
        }
    }
}

/// The number in `C12: text`, and the text.
fn numbered(letter: char, text: &str) -> (Option<u32>, &str) {
    let text = text.trim();
    let found = text.split_once(':').and_then(|(number, rest)| {
        let number = number.trim_matches('*').strip_prefix(letter)?;
        let rest = rest.trim_start_matches('*');
        Some((number.parse().ok()?, rest.trim()))
    });
    found.map_or((None, text), |(number, rest)| (Some(number), rest))
}

/// Reads `photo-albums (adds "Album names", changes "Albums")`.
fn read_becomes(text: &str) -> Vec<Result<Becomes, String>> {
    let wrong = || vec![Err(format!("{CAPABILITY} {text}"))];
    let parts = text.trim_end_matches(['.', ')']).split_once('(');
    let Some((capability, changes)) = parts else {
        return wrong();
    };
    let capability = capability.trim().trim_matches('`');
    // What is between two marks is at every second place.
    let words: Vec<_> = changes.split(['"', '“', '”']).collect();
    let pairs = words.chunks_exact(2).map(|pair| {
        let how = match pair[0].trim_matches([',', ' ']) {
            "adds" => How::Adds,
            "changes" => How::Changes,
            "removes" => How::Removes,
            _ => return Err(format!("{CAPABILITY} {text}")),
        };
        Ok(Becomes {
            capability: capability.into(),
            how,
            name: pair[1].trim().into(),
        })
    });
    let found: Vec<_> = pairs.collect();
    if found.is_empty() || !is_folder_name(capability) {
        return wrong();
    }
    found
}

/// It is a folder, so nothing else may be reached with it.
fn is_folder_name(name: &str) -> bool {
    let fits = |sign: char| sign.is_ascii_lowercase() || sign.is_ascii_digit() || sign == '-';
    !name.is_empty() && name.chars().all(fits)
}
