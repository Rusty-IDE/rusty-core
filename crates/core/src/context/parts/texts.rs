//! The texts of every context.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::read_xml::{read_xml, File};
use crate::protocol::{ContextName, Mode, Origin, PartName, Reason, ToolName, ToolSpec};

/// The built-in texts with the user's edits. Read once, so a text does not change while a run works.
#[derive(Debug)]
pub struct Texts {
    parts: BTreeMap<PartName, Part>,
    contexts: BTreeMap<ContextName, Vec<Include>>,
    outdated: Vec<PersonalEdit>,
}

/// A fixed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Its name.
    pub name: PartName,
    /// What the model reads.
    pub text: String,
    /// `User` for a personal edit.
    pub origin: Origin,
}

/// A text the user wrote in place of a built-in one. The app keeps it on the user's computer. It cannot give the agent
/// more access, because no permission is ever expressed in a text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalEdit {
    /// The part it replaces.
    pub part: PartName,
    /// The user's text.
    pub text: String,
    /// The built-in text the user saw. A different one now means that ours has changed since.
    pub replaces: Fingerprint,
}

/// Identifies a text. Equal fingerprints mean equal texts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fingerprint(pub String);

impl Fingerprint {
    /// The fingerprint of a text.
    pub fn of(text: &str) -> Self {
        Self(format!("{:x}", Sha256::digest(text)))
    }
}

/// A part of a context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Include {
    pub part: PartName,
    /// It is left out when the run does not have this tool.
    pub needs: Option<ToolName>,
    /// It is left out in every other mode.
    pub mode: Option<Mode>,
}

impl Include {
    fn left_out(&self, mode: Mode, tools: &[ToolSpec]) -> Option<Reason> {
        if self.mode.is_some_and(|only| only != mode) {
            return Some(Reason::new("this run is in another mode"));
        }
        let tool = self.needs.as_ref()?;
        let is_missing = !tools.iter().any(|spec| spec.is_called(tool));
        is_missing.then(|| Reason::new(format!("this run does not have the tool {}", tool.0)))
    }
}

/// A part, and why the run does not get it, if it does not.
pub struct Chosen<'a> {
    pub part: &'a Part,
    pub left_out: Option<Reason>,
}

impl Texts {
    /// The built-in texts, with these edits.
    pub fn new(edits: Vec<PersonalEdit>) -> Result<Self, PartError> {
        Self::from_xml(include_str!("texts.xml"), edits)
    }

    /// The texts in this XML, with these edits.
    pub(in crate::context) fn from_xml(
        xml: &str,
        edits: Vec<PersonalEdit>,
    ) -> Result<Self, PartError> {
        Ok(Self::from_file(read_xml(xml)?, edits))
    }

    fn from_file(file: File, edits: Vec<PersonalEdit>) -> Self {
        let mut outdated = Vec::new();
        let mut parts = file.parts;
        let mut edited = BTreeMap::new();
        for edit in edits {
            let built_in = parts.get(&edit.part).map(|text| Fingerprint::of(text));
            if built_in.as_ref() != Some(&edit.replaces) {
                outdated.push(edit.clone());
            }
            if parts.remove(&edit.part).is_some() {
                edited.insert(edit.part, edit.text);
            }
        }
        let part = |origin| {
            move |(name, text): (PartName, String)| {
                let part = Part {
                    name: name.clone(),
                    text,
                    origin,
                };
                (name, part)
            }
        };
        let parts = parts.into_iter().map(part(Origin::BuiltIn));
        Self {
            parts: parts
                .chain(edited.into_iter().map(part(Origin::User)))
                .collect(),
            contexts: file.contexts,
            outdated,
        }
    }

    /// Edits of texts that were changed or removed since. An edit of a changed text is still used. The app shows both, so
    /// the user can decide.
    pub fn outdated(&self) -> &[PersonalEdit] {
        &self.outdated
    }

    /// Every part, for a page where the user edits them.
    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.parts.values()
    }

    /// The parts of a context in the order the model reads them, those left out as well.
    pub(in crate::context) fn context(
        &self,
        name: &ContextName,
        mode: Mode,
        tools: &[ToolSpec],
    ) -> Result<Vec<Chosen<'_>>, PartError> {
        let unknown = || PartError::Unknown(name.clone());
        let includes = self.contexts.get(name).ok_or_else(unknown)?;
        let mut chosen = Vec::new();
        for include in includes {
            // Reading the file made sure that the part exists.
            let part = self.parts.get(&include.part);
            chosen.extend(part.map(|part| Chosen {
                part,
                left_out: include.left_out(mode, tools),
            }));
        }
        Ok(chosen)
    }
}

/// The texts cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PartError {
    /// There is no such context.
    #[error("there is no context \"{}\"", .0.0)]
    Unknown(ContextName),
    /// The file is wrong.
    #[error("the texts cannot be read: {0}")]
    Broken(String),
}
